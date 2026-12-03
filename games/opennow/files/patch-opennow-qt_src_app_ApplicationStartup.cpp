--- opennow-qt/src/app/ApplicationStartup.cpp.orig
+++ opennow-qt/src/app/ApplicationStartup.cpp
@@ -134,13 +134,15 @@
     QQuickWindow::setGraphicsApi(QSGRendererInterface::Direct3D11);
 #elif defined(Q_OS_MACOS)
     QQuickWindow::setGraphicsApi(QSGRendererInterface::Metal);
-#elif defined(Q_OS_LINUX)
+#elif defined(Q_OS_LINUX) || (defined(Q_OS_FREEBSD) && QT_CONFIG(vulkan))
+    // FreeBSD keeps Qt's default API when Qt was built without Vulkan, instead of selecting a
+    // renderer that does not exist. NO_SOFT_RENDERING still rejects such a build below.
     QQuickWindow::setGraphicsApi(QSGRendererInterface::Vulkan);
 #endif
     QQuickStyle::setStyle(u"Basic"_s);
 
     QGuiApplication application(argc, argv);
-#if defined(Q_OS_LINUX) && defined(NO_SOFT_RENDERING)
+#if (defined(Q_OS_LINUX) || defined(Q_OS_FREEBSD)) && defined(NO_SOFT_RENDERING)
 #if !QT_CONFIG(vulkan) || !__has_include(<vulkan/vulkan.h>)
     qCritical("NO_SOFT_RENDERING requires a Qt build with Vulkan support.");
     return EXIT_FAILURE;
@@ -154,7 +156,7 @@
     // On macOS, Cocoa must resolve the bundle's appearance-aware icon.
     QGuiApplication::setWindowIcon(applicationWindowIcon());
 #endif
-#if defined(Q_OS_LINUX) && QT_CONFIG(vulkan) && __has_include(<vulkan/vulkan.h>)
+#if (defined(Q_OS_LINUX) || defined(Q_OS_FREEBSD)) && QT_CONFIG(vulkan) && __has_include(<vulkan/vulkan.h>)
     LinuxVulkanGraphics::requestDeviceExtensions();
 #endif
     registerStreamVideoItemQmlType();
@@ -225,7 +227,7 @@
     );
     QObject::connect(&localization, &Localization::localeChanged,
                      &graphicsDevices, &GraphicsDeviceSelection::choicesChanged);
-#if defined(Q_OS_LINUX) && QT_CONFIG(vulkan) && __has_include(<vulkan/vulkan.h>)
+#if (defined(Q_OS_LINUX) || defined(Q_OS_FREEBSD)) && QT_CONFIG(vulkan) && __has_include(<vulkan/vulkan.h>)
     NativeStreamRuntime::initializeDiagnostics();
     LinuxVulkanGraphics::Device vulkanDevice;
 #ifdef NO_SOFT_RENDERING
@@ -238,7 +240,7 @@
 #endif
 #ifdef OPENNOW_EMBEDDED_STREAMER
     NativeStreamRuntime nativeStreamRuntime(nullptr,
-#if defined(Q_OS_LINUX) && QT_CONFIG(vulkan) && __has_include(<vulkan/vulkan.h>)
+#if (defined(Q_OS_LINUX) || defined(Q_OS_FREEBSD)) && QT_CONFIG(vulkan) && __has_include(<vulkan/vulkan.h>)
                                            vulkanDevice.handle(),
 #else
                                            nullptr,
@@ -404,7 +406,7 @@
 #ifdef OPENNOW_EMBEDDED_STREAMER
     streamPresentation.attach(rootWindow);
 #endif
-#if defined(Q_OS_LINUX) && QT_CONFIG(vulkan) && __has_include(<vulkan/vulkan.h>)
+#if (defined(Q_OS_LINUX) || defined(Q_OS_FREEBSD)) && QT_CONFIG(vulkan) && __has_include(<vulkan/vulkan.h>)
 #ifdef NO_SOFT_RENDERING
     if (!rootWindow || rootWindow->rendererInterface()->graphicsApi() != QSGRendererInterface::Vulkan) {
         qCritical("NO_SOFT_RENDERING requires the Qt Vulkan scene graph; software and other graphics APIs are forbidden.");
