package com.appclima.desktop

import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }

  // Ao sair do app, o widget de tela inicial se atualiza (local ou estação podem ter mudado).
  override fun onStop() {
    super.onStop()
    if (WidgetWork.hasWidgets(this)) WidgetWork.refreshNow(this)
  }
}
