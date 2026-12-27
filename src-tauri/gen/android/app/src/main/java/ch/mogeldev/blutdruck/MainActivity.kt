package ch.mogeldev.blutdruck

import android.content.res.Configuration
import android.os.Bundle
import android.view.View
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsCompat.Type

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // Ab Android 15 liegt die App unter den Systemleisten und der Tastatur: Platz dafür freihalten
    ViewCompat.setOnApplyWindowInsetsListener(findViewById<View>(android.R.id.content)) { v, insets ->
      val rand = insets.getInsets(Type.systemBars() or Type.displayCutout() or Type.ime())
      v.setPadding(rand.left, rand.top, rand.right, rand.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }

  // Wechsel hell/dunkel bei laufender App: die Bereiche hinter den Systemleisten nachziehen
  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    window.setBackgroundDrawableResource(R.color.grund)
    enableEdgeToEdge()
  }
}
