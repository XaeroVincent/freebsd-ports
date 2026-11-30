--- native/opennow-core/src/update_apply/tests.rs.orig
+++ native/opennow-core/src/update_apply/tests.rs
@@ -18,6 +18,20 @@
     assert!(validate_linux_install_kind(InstallKind::WindowsMsi, None).is_err());
 }
 
+#[cfg(target_os = "freebsd")]
+#[test]
+fn freebsd_packages_are_updated_through_pkg() {
+    assert!(external_update_message().is_some());
+    assert!(compatible_package_extension().is_err());
+    assert!(
+        detect_install_kind(
+            Path::new("/usr/local/bin/opennow-qt"),
+            Path::new("OpenNOW-Qt-1.0.0-FreeBSD-x64.txz"),
+        )
+        .is_err()
+    );
+}
+
 #[test]
 fn windows_zip_is_selected_until_the_install_is_msi_registered() {
     assert_eq!(windows_update_package_extension(false).unwrap(), "zip");
@@ -28,6 +42,7 @@
     assert!(WINDOWS_INSTALLER_REPLACEMENT_MESSAGE.contains("setup.exe"));
 }
 
+#[cfg(not(target_os = "freebsd"))]
 #[test]
 fn msi_registered_install_never_reaches_msiexec() {
     let directory = TempDir::new().unwrap();
@@ -801,6 +816,7 @@
     );
 }
 
+#[cfg(not(target_os = "freebsd"))]
 #[test]
 fn repeated_helper_invocation_preserves_cleaned_up_terminal_outcomes() {
     for status in [OutcomeStatus::Completed, OutcomeStatus::RolledBack] {
