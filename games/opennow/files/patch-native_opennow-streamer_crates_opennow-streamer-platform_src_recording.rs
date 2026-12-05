--- native/opennow-streamer/crates/opennow-streamer-platform/src/recording.rs.orig
+++ native/opennow-streamer/crates/opennow-streamer-platform/src/recording.rs
@@ -173,6 +173,85 @@
     )
 }
 
+/// Publishes without overwriting, for FreeBSD, which has no renameat2(RENAME_NOREPLACE).
+///
+/// link(2) is atomic and fails with EEXIST if the name is taken, so it is used wherever the
+/// filesystem supports hard links. Some filesystems (FAT, exFAT, some network mounts) do not,
+/// and failing there after a long recording would lose it, so those fall back to
+/// [`publish_by_claiming_the_name`].
+#[cfg_attr(not(target_os = "freebsd"), allow(dead_code))]
+fn publish_without_replacing(part: &Path, output: &Path) -> std::io::Result<()> {
+    publish_without_replacing_with(part, output, |path| std::fs::remove_file(path))
+}
+
+#[cfg_attr(not(target_os = "freebsd"), allow(dead_code))]
+fn publish_without_replacing_with(
+    part: &Path,
+    output: &Path,
+    remove_part: impl FnOnce(&Path) -> std::io::Result<()>,
+) -> std::io::Result<()> {
+    match std::fs::hard_link(part, output) {
+        Ok(()) => {
+            // The hard link is the commit: the recording now exists under its final name.
+            // Dropping the partial name is only cleanup, so failing to do it must not turn a
+            // published recording into an error (the caller would report it as failed). A stale
+            // partial name is a second name for the same file.
+            let _ = remove_part(part);
+            Ok(())
+        }
+        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Err(error),
+        Err(_) => publish_by_claiming_the_name(part, output),
+    }
+}
+
+/// Without hard links there is no atomic no-replace primitive, so the destination name is
+/// created exclusively (which fails if it exists) and the finished file is renamed over that
+/// empty claim after checking that the claim is still what is there. The claim stays open
+/// until then, so its inode cannot be recycled for a file another writer creates at the name:
+/// a writer that removes the claim and publishes its own file is detected and never
+/// overwritten, apart from the instant between that check and the rename.
+#[cfg_attr(not(target_os = "freebsd"), allow(dead_code))]
+fn publish_by_claiming_the_name(part: &Path, output: &Path) -> std::io::Result<()> {
+    let claim = OpenOptions::new()
+        .write(true)
+        .create_new(true)
+        .open(output)?;
+    let claimed = claim.metadata()?;
+    let result = rename_over_claim(part, output, &claimed);
+    drop(claim);
+    result
+}
+
+#[cfg_attr(not(target_os = "freebsd"), allow(dead_code))]
+fn rename_over_claim(
+    part: &Path,
+    output: &Path,
+    claimed: &std::fs::Metadata,
+) -> std::io::Result<()> {
+    if !is_same_file(&std::fs::symlink_metadata(output)?, claimed) {
+        return Err(std::io::Error::new(
+            std::io::ErrorKind::AlreadyExists,
+            "the claimed recording name was replaced by another writer",
+        ));
+    }
+    std::fs::rename(part, output).inspect_err(|_| {
+        let _ = std::fs::remove_file(output);
+    })
+}
+
+#[cfg(unix)]
+#[cfg_attr(not(target_os = "freebsd"), allow(dead_code))]
+fn is_same_file(left: &std::fs::Metadata, right: &std::fs::Metadata) -> bool {
+    use std::os::unix::fs::MetadataExt;
+    left.dev() == right.dev() && left.ino() == right.ino()
+}
+
+#[cfg(not(unix))]
+#[cfg_attr(not(target_os = "freebsd"), allow(dead_code))]
+fn is_same_file(_left: &std::fs::Metadata, _right: &std::fs::Metadata) -> bool {
+    true
+}
+
 pub(crate) fn publish_manual_recording(part: &Path, output: &Path) -> std::io::Result<()> {
     #[cfg(any(target_os = "linux", target_os = "macos"))]
     {
@@ -199,6 +278,10 @@
             Err(std::io::Error::last_os_error())
         }
     }
+    #[cfg(target_os = "freebsd")]
+    {
+        publish_without_replacing(part, output)
+    }
     #[cfg(target_os = "windows")]
     {
         use std::os::windows::ffi::OsStrExt;
@@ -226,7 +309,12 @@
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
@@ -1424,6 +1512,88 @@
         std::fs::remove_dir_all(directory).unwrap();
     }
 
+    #[test]
+    fn freebsd_publication_never_replaces_an_existing_recording() {
+        let directory = recording_test_directory("recording-no-replace");
+        let part = directory.join(".capture.mkv.part");
+        let output = directory.join("capture.mkv");
+        // The atomic hard-link path.
+        std::fs::write(&part, b"valid prefix").unwrap();
+        publish_without_replacing(&part, &output).unwrap();
+        assert!(!part.exists());
+        assert_eq!(std::fs::read(&output).unwrap(), b"valid prefix");
+        // An existing recording is kept, and the finished one stays recoverable.
+        std::fs::write(&part, b"later prefix").unwrap();
+        let error = publish_without_replacing(&part, &output).unwrap_err();
+        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
+        assert_eq!(std::fs::read(&output).unwrap(), b"valid prefix");
+        assert_eq!(std::fs::read(&part).unwrap(), b"later prefix");
+        std::fs::remove_dir_all(directory).unwrap();
+    }
+
+    #[test]
+    fn a_published_recording_is_not_an_error_when_the_partial_name_cannot_be_removed() {
+        let directory = recording_test_directory("recording-link-commit");
+        let part = directory.join(".capture.mkv.part");
+        let output = directory.join("capture.mkv");
+        std::fs::write(&part, b"finished recording").unwrap();
+        publish_without_replacing_with(&part, &output, |_| {
+            Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
+        })
+        .unwrap();
+        assert_eq!(std::fs::read(&output).unwrap(), b"finished recording");
+        // Only the cleanup failed; the data is intact under both names.
+        assert_eq!(std::fs::read(&part).unwrap(), b"finished recording");
+        std::fs::remove_dir_all(directory).unwrap();
+    }
+
+    #[test]
+    fn claiming_publication_needs_no_hard_links_and_detects_a_replaced_claim() {
+        let directory = recording_test_directory("recording-claim");
+        let part = directory.join(".capture.mkv.part");
+        let output = directory.join("capture.mkv");
+        std::fs::write(&part, b"valid prefix").unwrap();
+        publish_by_claiming_the_name(&part, &output).unwrap();
+        assert!(!part.exists());
+        assert_eq!(std::fs::read(&output).unwrap(), b"valid prefix");
+        // An existing recording is never replaced.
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
+    #[cfg(unix)]
+    #[test]
+    fn a_claim_replaced_by_another_writer_is_not_overwritten() {
+        let directory = recording_test_directory("recording-claim-replaced");
+        let part = directory.join(".capture.mkv.part");
+        let output = directory.join("capture.mkv");
+        std::fs::write(&part, b"finished recording").unwrap();
+        let claim = OpenOptions::new()
+            .write(true)
+            .create_new(true)
+            .open(&output)
+            .unwrap();
+        let claimed = claim.metadata().unwrap();
+        // Another writer removes the empty claim and publishes its own file at the name. The
+        // claim is still open, as in publish_by_claiming_the_name, so the inode is not reused.
+        std::fs::remove_file(&output).unwrap();
+        std::fs::write(&output, b"other writer").unwrap();
+        let error = rename_over_claim(&part, &output, &claimed).unwrap_err();
+        drop(claim);
+        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
+        assert_eq!(std::fs::read(&output).unwrap(), b"other writer");
+        assert_eq!(std::fs::read(&part).unwrap(), b"finished recording");
+        std::fs::remove_dir_all(directory).unwrap();
+    }
+
     #[cfg(target_os = "windows")]
     #[test]
     fn windows_manual_publication_preserves_long_unicode_paths_and_existing_targets() {
