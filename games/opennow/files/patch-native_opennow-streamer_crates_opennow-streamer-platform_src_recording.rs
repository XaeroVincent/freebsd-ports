--- native/opennow-streamer/crates/opennow-streamer-platform/src/recording.rs.orig
+++ native/opennow-streamer/crates/opennow-streamer-platform/src/recording.rs
@@ -173,6 +173,22 @@
     )
 }
 
+/// Publishes without overwriting and without hard links. FreeBSD has no
+/// renameat2(RENAME_NOREPLACE), and link(2) is not supported on every filesystem (FAT, exFAT),
+/// where failing after a long recording would lose it. Instead the destination name is created
+/// exclusively, which fails if it exists, and the finished file is renamed over that empty
+/// placeholder.
+#[cfg_attr(not(target_os = "freebsd"), allow(dead_code))]
+fn publish_by_claiming_the_name(part: &Path, output: &Path) -> std::io::Result<()> {
+    OpenOptions::new()
+        .write(true)
+        .create_new(true)
+        .open(output)?;
+    std::fs::rename(part, output).inspect_err(|_| {
+        let _ = std::fs::remove_file(output);
+    })
+}
+
 pub(crate) fn publish_manual_recording(part: &Path, output: &Path) -> std::io::Result<()> {
     #[cfg(any(target_os = "linux", target_os = "macos"))]
     {
@@ -199,6 +215,10 @@
             Err(std::io::Error::last_os_error())
         }
     }
+    #[cfg(target_os = "freebsd")]
+    {
+        publish_by_claiming_the_name(part, output)
+    }
     #[cfg(target_os = "windows")]
     {
         use std::os::windows::ffi::OsStrExt;
@@ -226,7 +246,12 @@
             Err(std::io::Error::last_os_error())
         }
     }
-    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
+    #[cfg(not(any(
+        target_os = "linux",
+        target_os = "freebsd",
+        target_os = "macos",
+        target_os = "windows"
+    )))]
     {
         let _ = (part, output);
         Err(std::io::Error::new(
@@ -1424,6 +1449,28 @@
         std::fs::remove_dir_all(directory).unwrap();
     }
 
+    #[test]
+    fn claiming_publication_never_replaces_and_needs_no_hard_links() {
+        let directory = recording_test_directory("recording-claim");
+        let part = directory.join(".capture.mkv.part");
+        let output = directory.join("capture.mkv");
+        std::fs::write(&part, b"valid prefix").unwrap();
+        publish_by_claiming_the_name(&part, &output).unwrap();
+        assert!(!part.exists());
+        assert_eq!(std::fs::read(&output).unwrap(), b"valid prefix");
+        // An existing recording is never replaced, and the finished one is kept.
+        std::fs::write(&part, b"later prefix").unwrap();
+        let error = publish_by_claiming_the_name(&part, &output).unwrap_err();
+        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
+        assert_eq!(std::fs::read(&output).unwrap(), b"valid prefix");
+        assert_eq!(std::fs::read(&part).unwrap(), b"later prefix");
+        // A failed rename gives the claimed name back.
+        let other = directory.join("other.mkv");
+        assert!(publish_by_claiming_the_name(&directory.join("missing.part"), &other).is_err());
+        assert!(!other.exists());
+        std::fs::remove_dir_all(directory).unwrap();
+    }
+
     #[cfg(target_os = "windows")]
     #[test]
     fn windows_manual_publication_preserves_long_unicode_paths_and_existing_targets() {
