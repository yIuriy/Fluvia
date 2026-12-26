package com.appclima.desktop

import android.os.Bundle
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    Notices.createChannels(this)
    AlertWork.schedule(this)
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    webView.addJavascriptInterface(PowerBridge(applicationContext), "FluviaPower")
  }

  override fun onResume() {
    super.onResume()
    Background.setUnmetered(AlertWork.unmetered(this))
  }

  // Ao sair do app, o widget de tela inicial se atualiza (local ou estação podem ter mudado).
  override fun onStop() {
    super.onStop()
    if (WidgetWork.hasWidgets(this)) WidgetWork.refreshNow(this)
    AlertWork.checkNow(this)
  }
}
