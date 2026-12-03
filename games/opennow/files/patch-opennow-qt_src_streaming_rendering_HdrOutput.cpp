--- opennow-qt/src/streaming/rendering/HdrOutput.cpp.orig
+++ opennow-qt/src/streaming/rendering/HdrOutput.cpp
@@ -114,7 +114,7 @@
     s_supported.store(state.supported);
     QMetaObject::invokeMethod(this, [this, state]() mutable {
         const auto wayland = m_waylandOutput->state();
-#if defined(Q_OS_LINUX)
+#if defined(Q_OS_LINUX) || defined(Q_OS_FREEBSD)
         state.supported = state.supported && wayland.supported;
 #endif
         DisplayData next;
@@ -184,7 +184,7 @@
             && (sc->format() != QRhiSwapChain::HDR10
                 || (m_outputPass && m_outputPass->matches(d->rhi, sc)))) return;
     const auto waylandOutput = m_waylandOutput->state();
-#if defined(Q_OS_LINUX)
+#if defined(Q_OS_LINUX) || defined(Q_OS_FREEBSD)
     const bool platformReady = waylandOutput.supported;
 #else
     const bool platformReady = true;
