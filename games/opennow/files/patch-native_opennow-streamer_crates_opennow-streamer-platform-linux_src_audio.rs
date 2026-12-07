--- native/opennow-streamer/crates/opennow-streamer-platform-linux/src/audio.rs.orig
+++ native/opennow-streamer/crates/opennow-streamer-platform-linux/src/audio.rs
@@ -599,7 +599,13 @@
                     std::thread::sleep(std::time::Duration::from_millis(2));
                     continue;
                 }
-                if written as c_int == -libc::ESTRPIPE {
+                // ESTRPIPE is Linux-specific. alsa-lib's non-Linux compatibility header defines
+                // it as ESPIPE, so that is what a suspended PCM returns on FreeBSD.
+                #[cfg(target_os = "freebsd")]
+                const ESTRPIPE: c_int = libc::ESPIPE;
+                #[cfg(not(target_os = "freebsd"))]
+                const ESTRPIPE: c_int = libc::ESTRPIPE;
+                if written as c_int == -ESTRPIPE {
                     return Err(Error::DeviceLost {
                         subsystem: Subsystem::Alsa,
                         reason: "PCM output was suspended".to_owned(),
@@ -656,11 +662,89 @@
     silence: Vec<u8>,
     lead: Vec<f32>,
     channels: usize,
+    playout: PlayoutClock,
     command: Command,
     process: Option<PipeWireProcess>,
     last_restart: Option<Instant>,
 }
 
+/// Estimates how much audio is queued in pw-cat's input pipe from what was written and when,
+/// assuming pw-cat plays in real time. FIONREAD on the write end of a pipe only reports the
+/// queue on Linux: on FreeBSD pipes are bidirectional and the write end sees data readable the
+/// other way, so it always reads 0 there.
+struct PlayoutClock {
+    samples_per_second: f64,
+    /// When everything written so far will have been played.
+    ends_at: Option<Instant>,
+}
+
+impl PlayoutClock {
+    fn new(sample_rate: u32, channels: usize) -> Self {
+        Self {
+            samples_per_second: f64::from(sample_rate) * channels as f64,
+            ends_at: None,
+        }
+    }
+
+    /// Samples written but not yet played at `now`.
+    #[cfg_attr(target_os = "linux", allow(dead_code))]
+    fn queued_samples(&self, now: Instant) -> usize {
+        self.ends_at.map_or(0, |ends_at| {
+            (ends_at.saturating_duration_since(now).as_secs_f64() * self.samples_per_second)
+                as usize
+        })
+    }
+
+    /// Accounts for `samples` written at `now`. Playback continues from the end of the queue, or
+    /// from `now` when the queue had already run dry.
+    fn record_written(&mut self, now: Instant, samples: usize) {
+        let start = self.ends_at.filter(|ends_at| *ends_at > now).unwrap_or(now);
+        self.ends_at =
+            Some(start + Duration::from_secs_f64(samples as f64 / self.samples_per_second));
+    }
+
+    fn reset(&mut self) {
+        self.ends_at = None;
+    }
+}
+
+/// How many samples of lead to write before the next PCM: only when the queue has dropped low
+/// enough that it needs priming, never just because the queue could not be measured.
+fn lead_samples_to_prime(lead_len: usize, queued_samples: usize, channels: usize) -> usize {
+    if queued_samples < lead_len / 4 {
+        (lead_len - queued_samples)
+            .next_multiple_of(channels)
+            .min(lead_len)
+    } else {
+        0
+    }
+}
+
+/// Samples written to pw-cat that it has not read yet.
+fn pipewire_queued_samples(process: &PipeWireProcess, playout: &PlayoutClock) -> Result<usize> {
+    #[cfg(target_os = "linux")]
+    {
+        let _ = playout;
+        let mut queued: c_int = 0;
+        if unsafe {
+            libc::ioctl(
+                std::os::fd::AsRawFd::as_raw_fd(&process.stdin),
+                libc::FIONREAD,
+                &mut queued,
+            )
+        } < 0
+        {
+            return Err(Error::io(Subsystem::PipeWire, io::Error::last_os_error()));
+        }
+        Ok(queued as usize / mem::size_of::<f32>())
+    }
+    #[cfg(not(target_os = "linux"))]
+    {
+        let _ = process;
+        Ok(playout.queued_samples(Instant::now()))
+    }
+}
+
 struct PipeWireProcess {
     child: Child,
     stdin: ChildStdin,
@@ -734,6 +818,7 @@
                     / 1000
             ],
             channels: config.channels as usize,
+            playout: PlayoutClock::new(config.sample_rate, config.channels as usize),
         })
     }
 }
@@ -794,25 +879,16 @@
                 reason: format!("pw-cat exited with {status}"),
             });
         }
-        let mut queued: c_int = 0;
-        if unsafe {
-            libc::ioctl(
-                std::os::fd::AsRawFd::as_raw_fd(&process.stdin),
-                libc::FIONREAD,
-                &mut queued,
-            )
-        } < 0
-        {
-            return Err(Error::io(Subsystem::PipeWire, io::Error::last_os_error()));
-        }
-        let queued_samples = queued as usize / mem::size_of::<f32>();
-        if queued_samples < self.lead.len() / 4 {
+        let queued_samples = pipewire_queued_samples(process, &self.playout)?;
+        let prime = lead_samples_to_prime(self.lead.len(), queued_samples, self.channels);
+        if prime > 0 {
             write_pipewire_pcm(
                 &mut process.stdin,
-                &self.lead[..(self.lead.len() - queued_samples).next_multiple_of(self.channels)],
+                &self.lead[..prime],
                 &self.silence,
                 &self.muted,
                 cancelled,
+                &mut self.playout,
             )?;
         }
         write_pipewire_pcm(
@@ -821,7 +897,9 @@
             &self.silence,
             &self.muted,
             cancelled,
-        )
+            &mut self.playout,
+        )?;
+        Ok(())
     }
 
     fn restart(&mut self) -> Result<bool> {
@@ -837,19 +915,25 @@
         }
         self.last_restart = Some(Instant::now());
         self.process = Some(PipeWireProcess::spawn(&mut self.command)?);
+        self.playout.reset();
         Ok(true)
     }
 }
 
+/// Writes `pcm` to pw-cat, recording each sample with `playout` as soon as the pipe accepts it.
+/// The loop can wait for the reader to drain the pipe, so counting the whole buffer once it
+/// returns would include audio that has already been played.
 fn write_pipewire_pcm(
     writer: &mut impl Write,
     pcm: &[f32],
     silence: &[u8],
     muted: &std::sync::atomic::AtomicBool,
     cancelled: &dyn Fn() -> bool,
+    playout: &mut PlayoutClock,
 ) -> Result<()> {
     let bytes = unsafe { slice::from_raw_parts(pcm.as_ptr().cast::<u8>(), mem::size_of_val(pcm)) };
     let mut offset = 0;
+    let mut recorded_samples = 0;
     let mut sample_muted = false;
     let deadline = Instant::now() + AUDIO_WRITE_TIMEOUT;
     while offset < bytes.len() {
@@ -882,7 +966,15 @@
                     reason: "pw-cat closed its input".to_owned(),
                 });
             }
-            Ok(written) => offset += written,
+            Ok(written) => {
+                offset += written;
+                // A sample split across writes is counted once its last byte is accepted.
+                let accepted_samples = offset / mem::size_of::<f32>();
+                if accepted_samples > recorded_samples {
+                    playout.record_written(Instant::now(), accepted_samples - recorded_samples);
+                    recorded_samples = accepted_samples;
+                }
+            }
             Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
             Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                 std::thread::sleep(std::time::Duration::from_millis(2));
@@ -922,6 +1014,16 @@
     use super::*;
     use opus::{Application, Channels, Encoder as OpusEncoder};
 
+    // ESTRPIPE is a Linux-only libc constant; alsa-lib's non-Linux compatibility header (and the
+    // production code above) uses ESPIPE for it on FreeBSD.
+    #[cfg(not(target_os = "freebsd"))]
+    const TEST_ESTRPIPE: libc::c_int = libc::ESTRPIPE;
+    #[cfg(target_os = "freebsd")]
+    const TEST_ESTRPIPE: libc::c_int = libc::ESPIPE;
+
+    // The pipe-size helpers shrink the pipe with F_SETPIPE_SZ, which only Linux has, so that a
+    // stalled child backs writes up quickly; the tests built on them are Linux-only too.
+    #[cfg(target_os = "linux")]
     fn pipewire_test_command(script: &str) -> Command {
         let mut command = Command::new("/bin/sh");
         command
@@ -932,6 +1034,7 @@
         command
     }
 
+    #[cfg(target_os = "linux")]
     fn pipewire_test_sink(script: &str) -> PipeWireSink {
         let mut command = pipewire_test_command(script);
         let process = PipeWireProcess::spawn(&mut command).expect("audio child");
@@ -952,6 +1055,7 @@
             silence: vec![0; 46_080],
             lead: Vec::new(),
             channels: 2,
+            playout: PlayoutClock::new(48_000, 2),
         }
     }
 
@@ -985,7 +1089,7 @@
             _: *const c_void,
             _: libc::c_ulong,
         ) -> libc::c_long {
-            -libc::ESTRPIPE as libc::c_long
+            -TEST_ESTRPIPE as libc::c_long
         }
 
         unsafe extern "C" fn recover(_: *mut c_void, _: c_int, _: c_int) -> c_int {
@@ -1017,6 +1121,7 @@
         assert_eq!(RECOVER_CALLS.load(std::sync::atomic::Ordering::Relaxed), 0);
     }
 
+    #[cfg(target_os = "linux")]
     #[test]
     fn pipewire_stalled_child_is_reaped_before_replacement_and_on_shutdown() {
         let mut sink = pipewire_test_sink("exec sleep 30");
@@ -1039,6 +1144,7 @@
         assert_child_reaped(new_pid);
     }
 
+    #[cfg(target_os = "linux")]
     #[test]
     fn pipewire_child_exit_is_detected_and_the_same_command_can_restart() {
         let mut sink = pipewire_test_sink("exec cat > /dev/null");
@@ -1055,6 +1161,7 @@
             .expect("recovered output");
     }
 
+    #[cfg(target_os = "linux")]
     #[test]
     fn pipewire_failed_restart_leaves_no_old_child() {
         let mut sink = pipewire_test_sink("exec sleep 30");
@@ -1069,6 +1176,7 @@
         ));
     }
 
+    #[cfg(target_os = "linux")]
     #[test]
     fn pipewire_persistent_stall_cannot_respawn_continuously() {
         let mut sink = pipewire_test_sink("exec sleep 30");
@@ -1092,6 +1200,7 @@
         }
     }
 
+    #[cfg(target_os = "linux")]
     #[test]
     fn pipewire_stalled_child_observes_shutdown_cancellation() {
         let mut sink = pipewire_test_sink("exec sleep 30");
@@ -1453,6 +1562,7 @@
             &[0; 3840],
             &AudioConfig::default().muted,
             &|| start.elapsed() >= std::time::Duration::from_secs(1),
+            &mut PlayoutClock::new(48_000, 2),
         );
         assert!(
             matches!(
@@ -1489,6 +1599,7 @@
             &[0; 3840],
             &AudioConfig::default().muted,
             &|| start.elapsed() >= Duration::from_secs(1),
+            &mut PlayoutClock::new(48_000, 2),
         );
         assert!(
             matches!(result, Err(Error::DeviceLost { .. })),
@@ -1496,6 +1607,7 @@
         );
     }
 
+    #[cfg(target_os = "linux")]
     #[test]
     fn pipewire_output_keeps_a_lead_ahead_of_the_reader() {
         let mut sink = pipewire_test_sink("sleep 5");
@@ -1517,6 +1629,124 @@
     }
 
     #[test]
+    fn playout_clock_tracks_what_pw_cat_has_not_played_yet() {
+        let start = Instant::now();
+        // 1000 frames per second, two channels.
+        let mut clock = PlayoutClock::new(1_000, 2);
+        assert_eq!(clock.queued_samples(start), 0);
+        clock.record_written(start, 2_000);
+        assert_eq!(clock.queued_samples(start), 2_000);
+        assert_eq!(
+            clock.queued_samples(start + Duration::from_millis(400)),
+            1_200
+        );
+        // Writes queue behind what is already playing.
+        clock.record_written(start + Duration::from_millis(400), 2_000);
+        assert_eq!(
+            clock.queued_samples(start + Duration::from_millis(400)),
+            3_200
+        );
+        // Once drained the queue is empty, and the next write starts from that moment.
+        assert_eq!(clock.queued_samples(start + Duration::from_secs(5)), 0);
+        clock.record_written(start + Duration::from_secs(5), 1_000);
+        assert_eq!(clock.queued_samples(start + Duration::from_secs(5)), 1_000);
+        clock.reset();
+        assert_eq!(clock.queued_samples(start + Duration::from_secs(5)), 0);
+    }
+
+    /// A pipe that accepts a few bytes per call and takes real time to do it, like a reader that
+    /// drains slower than the writer is waiting.
+    struct DrainingWriter {
+        accept: usize,
+        delay: Duration,
+    }
+
+    impl Write for DrainingWriter {
+        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
+            std::thread::sleep(self.delay);
+            Ok(buffer.len().min(self.accept))
+        }
+
+        fn flush(&mut self) -> io::Result<()> {
+            Ok(())
+        }
+    }
+
+    #[test]
+    fn playout_counts_samples_as_the_pipe_accepts_them() {
+        // 10 ms of audio (960 stereo samples at 48 kHz) pushed through a pipe that takes 24 samples
+        // every 2 ms: the write takes about 80 ms, so by the time it returns everything but the
+        // last chunk has been played. Counting the whole buffer afterwards would report ~10 ms
+        // (960 samples) still queued, and the lead would then not be primed.
+        let mut clock = PlayoutClock::new(48_000, 2);
+        let mut writer = DrainingWriter {
+            accept: 24 * mem::size_of::<f32>(),
+            delay: Duration::from_millis(2),
+        };
+        write_pipewire_pcm(
+            &mut writer,
+            &[0.0; 960],
+            &[0; 3840],
+            &AudioConfig::default().muted,
+            &|| false,
+            &mut clock,
+        )
+        .unwrap();
+        assert!(clock.queued_samples(Instant::now()) <= 24);
+    }
+
+    #[test]
+    fn playout_counts_a_sample_split_across_writes_once() {
+        // One sample per second, so 4 samples are 4 s of audio no matter how long the test takes.
+        let start = Instant::now();
+        let mut clock = PlayoutClock::new(1, 1);
+        let mut writer = DrainingWriter {
+            accept: 6,
+            delay: Duration::ZERO,
+        };
+        write_pipewire_pcm(
+            &mut writer,
+            &[0.0; 4],
+            &[0; 16],
+            &AudioConfig::default().muted,
+            &|| false,
+            &mut clock,
+        )
+        .unwrap();
+        let queued = clock.ends_at.unwrap() - start;
+        assert!(queued >= Duration::from_millis(3_900) && queued < Duration::from_millis(4_500));
+    }
+
+    #[test]
+    fn lead_is_written_only_when_the_queue_needs_priming() {
+        // 40 ms of lead at 48 kHz stereo.
+        let lead = 48_000 * 2 * PIPEWIRE_LEAD_MS / 1000;
+        assert_eq!(lead_samples_to_prime(lead, 0, 2), lead);
+        assert_eq!(lead_samples_to_prime(lead, lead / 8, 2), lead - lead / 8);
+        assert_eq!(lead_samples_to_prime(lead, lead / 4, 2), 0);
+        assert_eq!(lead_samples_to_prime(lead, lead, 2), 0);
+        assert_eq!(lead_samples_to_prime(0, 0, 2), 0);
+
+        // A stream of 10 ms writes on a clock that cannot see the pipe (the FreeBSD case) primes
+        // once, then not again while the queue is held at the lead: a zero estimate on every
+        // write would prepend the lead every time.
+        let start = Instant::now();
+        let mut clock = PlayoutClock::new(48_000, 2);
+        let packet = 48_000 * 2 / 100;
+        let mut primed = 0;
+        for index in 0..20_u32 {
+            let now = start + Duration::from_millis(10) * index;
+            let prime = lead_samples_to_prime(lead, clock.queued_samples(now), 2);
+            if prime > 0 {
+                primed += 1;
+                clock.record_written(now, prime);
+            }
+            clock.record_written(now, packet);
+        }
+        assert_eq!(primed, 1);
+    }
+
+    #[test]
     fn pipewire_transient_backpressure_preserves_pcm() {
         struct BackpressuredWriter {
             attempts: usize,
@@ -1549,6 +1779,7 @@
             &[0; 16],
             &AudioConfig::default().muted,
             &|| false,
+            &mut PlayoutClock::new(48_000, 2),
         )
         .expect("temporary backpressure");
         assert_eq!(
@@ -1568,13 +1799,27 @@
         config
             .muted
             .store(true, std::sync::atomic::Ordering::Release);
-        write_pipewire_pcm(&mut bytes, &samples, &[0; 16], &config.muted, &|| false)
-            .expect("muted PCM");
+        write_pipewire_pcm(
+            &mut bytes,
+            &samples,
+            &[0; 16],
+            &config.muted,
+            &|| false,
+            &mut PlayoutClock::new(48_000, 2),
+        )
+        .expect("muted PCM");
         config
             .muted
             .store(false, std::sync::atomic::Ordering::Release);
-        write_pipewire_pcm(&mut bytes, &samples, &[0; 16], &config.muted, &|| false)
-            .expect("audible PCM");
+        write_pipewire_pcm(
+            &mut bytes,
+            &samples,
+            &[0; 16],
+            &config.muted,
+            &|| false,
+            &mut PlayoutClock::new(48_000, 2),
+        )
+        .expect("audible PCM");
         assert!(bytes[..24].iter().all(|value| *value == 0));
         let expected: Vec<_> = samples.into_iter().flat_map(f32::to_ne_bytes).collect();
         assert_eq!(&bytes[24..], expected);
@@ -1607,8 +1852,15 @@
             bytes: Vec::new(),
             muted: &muted,
         };
-        write_pipewire_pcm(&mut writer, &[0.375, -0.375], &[0; 8], &muted, &|| false)
-            .expect("partial PCM writes");
+        write_pipewire_pcm(
+            &mut writer,
+            &[0.375, -0.375],
+            &[0; 8],
+            &muted,
+            &|| false,
+            &mut PlayoutClock::new(48_000, 2),
+        )
+        .expect("partial PCM writes");
         let expected: Vec<_> = [0.375_f32, 0.0]
             .into_iter()
             .flat_map(f32::to_ne_bytes)
