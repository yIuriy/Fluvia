package com.appclima.desktop

import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.os.Bundle
import android.util.Log
import android.view.View
import android.widget.RemoteViews
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.ln
import kotlin.math.tan

/**
 * Widget "Radar": chuva da RainViewer (zoom 7) sobre o mapa cinza-escuro da Esri (zoom 8),
 * centrado no local, igual ao widget do PC. O WorkManager baixa os tiles para o cache do app;
 * o widget monta a imagem no tamanho que o launcher deu. Tiles do mapa base não mudam e
 * ficam guardados; os do radar são trocados a cada atualização.
 */
class RadarWidget : AppWidgetProvider() {

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        render(context, manager, ids)
        WidgetWork.schedule(context)
        WidgetWork.refreshNow(context)
    }

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, newOptions: Bundle) =
        render(context, manager, intArrayOf(id))

    override fun onEnabled(context: Context) = WidgetWork.schedule(context)

    override fun onDisabled(context: Context) = WidgetWork.cancel(context)

    companion object {
        private const val TAG = "FluviaWidget"
        private const val USER_AGENT = "Fluvia/0.3 (widget Android)"
        private const val RADAR_ZOOM = 7 // máximo da RainViewer
        private const val BASE_ZOOM = 8
        private const val VIEW_W = 1.2 // largura do mapa em tiles do zoom 7 (~325 km no RS)
        private const val MAX_VIEW_H = 1.5 // os tiles baixados cobrem até 1,5 tile de altura
        private const val CORNER_DP = 18f // mesmo arredondamento do fundo dos outros widgets

        private fun baseDir(ctx: Context) = File(ctx.cacheDir, "radar_base").apply { mkdirs() }
        private fun radarDir(ctx: Context) = File(ctx.cacheDir, "radar_now").apply { mkdirs() }

        // ---------- Busca (roda no WorkManager) ----------

        private fun download(url: String, to: File): Boolean {
            val conn = URL(url).openConnection() as HttpURLConnection
            conn.connectTimeout = 15_000
            conn.readTimeout = 30_000
            conn.setRequestProperty("User-Agent", USER_AGENT)
            return try {
                if (conn.responseCode !in 200..299) return false
                val tmp = File(to.parentFile, to.name + ".tmp")
                conn.inputStream.use { input -> tmp.outputStream().use { input.copyTo(it) } }
                tmp.renameTo(to)
            } finally {
                conn.disconnect()
            }
        }

        private fun tileXY(lat: Double, lon: Double, z: Int): Pair<Double, Double> {
            val n = (1 shl z).toDouble()
            val r = Math.toRadians(lat)
            return (lon + 180) / 360 * n to (1 - ln(tan(r) + 1 / cos(r)) / PI) / 2 * n
        }

        /** Baixa o quadro de radar mais recente e o mapa base que faltar. Devolve true se deu certo. */
        fun fetch(ctx: Context, lat: Double, lon: Double): Boolean = try {
            val maps = JSONObject(
                (URL("https://api.rainviewer.com/public/weather-maps.json").openConnection() as HttpURLConnection).run {
                    setRequestProperty("User-Agent", USER_AGENT)
                    connectTimeout = 15_000
                    readTimeout = 30_000
                    try { inputStream.bufferedReader().use { it.readText() } } finally { disconnect() }
                }
            )
            val past = maps.getJSONObject("radar").getJSONArray("past")
            val frame = past.getJSONObject(past.length() - 1)
            val host = maps.getString("host")
            val path = frame.getString("path")

            // Radar: 3×3 tiles do zoom 7 em volta do local (cobre a janela de 1,2 × até 1,5 tiles).
            val (rx, ry) = tileXY(lat, lon, RADAR_ZOOM)
            val n7 = 1 shl RADAR_ZOOM
            radarDir(ctx).listFiles()?.forEach { it.delete() }
            for (ty in floor(ry).toInt() - 1..floor(ry).toInt() + 1) for (tx in floor(rx).toInt() - 1..floor(rx).toInt() + 1) {
                val x = ((tx % n7) + n7) % n7
                download("$host$path/256/$RADAR_ZOOM/$x/$ty/2/1_1.png", File(radarDir(ctx), "${x}_$ty.png"))
            }
            // Mapa base: 5×5 tiles do zoom 8, baixados só uma vez.
            val (bx, by) = tileXY(lat, lon, BASE_ZOOM)
            val n8 = 1 shl BASE_ZOOM
            for (ty in floor(by).toInt() - 2..floor(by).toInt() + 2) for (tx in floor(bx).toInt() - 2..floor(bx).toInt() + 2) {
                val x = ((tx % n8) + n8) % n8
                val f = File(baseDir(ctx), "${BASE_ZOOM}_${x}_$ty.png")
                if (!f.exists()) download(
                    "https://server.arcgisonline.com/ArcGIS/rest/services/Canvas/World_Dark_Gray_Base/MapServer/tile/$BASE_ZOOM/$ty/$x",
                    f,
                )
            }
            ctx.getSharedPreferences(WidgetData.PREFS, Context.MODE_PRIVATE).edit()
                .putLong("radar_time", frame.getLong("time") * 1000)
                .putFloat("radar_lat", lat.toFloat())
                .putFloat("radar_lon", lon.toFloat())
                .apply()
            true
        } catch (e: Exception) {
            Log.w(TAG, "radar: $e")
            false
        }

        // ---------- Desenho ----------

        fun updateAll(context: Context) {
            val ids = Widgets.ids(context, RadarWidget::class.java)
            if (ids.isNotEmpty()) render(context, AppWidgetManager.getInstance(context), ids)
        }

        private fun render(context: Context, manager: AppWidgetManager, ids: IntArray) {
            for (id in ids) {
                val (w, h) = Widgets.sizeDp(manager, id, 180, 180)
                manager.updateAppWidget(id, build(context, w, h))
            }
        }

        private fun build(context: Context, wDp: Int, hDp: Int): RemoteViews {
            val v = RemoteViews(context.packageName, R.layout.radar_widget)
            Widgets.decorate(context, v)
            val p = context.getSharedPreferences(WidgetData.PREFS, Context.MODE_PRIVATE)
            if (!p.contains("radar_time")) {
                v.setTextViewText(R.id.reading_time, context.getString(R.string.widget_loading))
                return v
            }
            v.setTextViewText(R.id.reading_time, WidgetData.formatTime(p.getLong("radar_time", 0)))
            v.setImageViewBitmap(
                R.id.map,
                map(context, p.getFloat("radar_lat", 0f).toDouble(), p.getFloat("radar_lon", 0f).toDouble(), wDp, hDp),
            )
            v.setViewVisibility(R.id.map, View.VISIBLE)
            return v
        }

        /** Monta mapa base + radar + marcador do local num Bitmap com cantos arredondados. */
        private fun map(context: Context, lat: Double, lon: Double, wDp: Int, hDp: Int): Bitmap {
            // Densidade limitada a 2×: imagem nítida sem estourar o limite de memória do widget.
            val d = minOf(context.resources.displayMetrics.density, 2f)
            val w = (wDp * d).toInt().coerceAtLeast(1)
            val h = (hDp * d).toInt().coerceAtLeast(1)
            val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
            val c = Canvas(bmp)
            val r = CORNER_DP * d
            c.clipPath(Path().apply { addRoundRect(RectF(0f, 0f, w.toFloat(), h.toFloat()), r, r, Path.Direction.CW) })
            c.drawColor(0xFF1E2A38.toInt())

            // Janela: largura fixa em km; altura proporcional ao widget (até o que foi baixado).
            var vw = VIEW_W
            var vh = vw * h / w
            if (vh > MAX_VIEW_H) { vh = MAX_VIEW_H; vw = vh * w / h }
            val paint = Paint(Paint.FILTER_BITMAP_FLAG)
            layer(c, paint, lat, lon, BASE_ZOOM, vw, vh, w) { x, y -> File(baseDir(context), "${BASE_ZOOM}_${x}_$y.png") }
            paint.alpha = 220
            layer(c, paint, lat, lon, RADAR_ZOOM, vw, vh, w) { x, y -> File(radarDir(context), "${x}_$y.png") }

            // Marcador do local: ponto terra com borda clara, no centro.
            val cx = w / 2f
            val cy = h / 2f
            c.drawCircle(cx, cy, 6 * d, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFF3EEDF.toInt() })
            c.drawCircle(cx, cy, 4 * d, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFE0A75E.toInt() })
            return bmp
        }

        /** Desenha os tiles de uma camada que cobrem a janela (vw × vh tiles do zoom 7). */
        private fun layer(
            c: Canvas, paint: Paint, lat: Double, lon: Double, z: Int, vw: Double, vh: Double, wPx: Int,
            file: (Int, Int) -> File,
        ) {
            val n = 1 shl z
            val scale = (1 shl (z - RADAR_ZOOM)).toDouble()
            val vwz = vw * scale
            val vhz = vh * scale
            val (xf, yf) = tileXY(lat, lon, z)
            val x0 = xf - vwz / 2
            val y0 = yf - vhz / 2
            val tilePx = wPx / vwz
            for (ty in floor(y0).toInt()..floor(y0 + vhz).toInt()) for (tx in floor(x0).toInt()..floor(x0 + vwz).toInt()) {
                val f = file(((tx % n) + n) % n, ty)
                if (!f.exists()) continue
                val tile = BitmapFactory.decodeFile(f.path) ?: continue
                val left = ((tx - x0) * tilePx).toFloat()
                val top = ((ty - y0) * tilePx).toFloat()
                // +1 px evita frestas entre tiles por arredondamento.
                c.drawBitmap(tile, null, RectF(left, top, left + tilePx.toFloat() + 1, top + tilePx.toFloat() + 1), paint)
                tile.recycle()
            }
        }
    }
}
