package com.appclima.desktop

import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.os.Bundle
import android.view.View
import android.widget.RemoteViews
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * Widget "Estação": leitura da estação meteorológica mais próxima (Defesa Civil RS ou aeroporto),
 * com temperatura, máx./mín. do dia, umidade, vento, chuva, pressão e gráfico de 24 h.
 */
class StationWidget : AppWidgetProvider() {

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
        private const val WARM = 0xFFE0A75E.toInt() // terra: cor do gráfico de temperatura
        private val COMPASS = listOf("N", "NE", "L", "SE", "S", "SO", "O", "NO")

        fun updateAll(context: Context) {
            val ids = Widgets.ids(context, StationWidget::class.java)
            if (ids.isNotEmpty()) render(context, AppWidgetManager.getInstance(context), ids)
        }

        private fun render(context: Context, manager: AppWidgetManager, ids: IntArray) {
            for (id in ids) {
                val (w, h) = Widgets.sizeDp(manager, id, 250, 180)
                manager.updateAppWidget(id, build(context, w, h))
            }
        }

        private fun fmt(v: Double, decimals: Int = 0) = WidgetData.formatNumber(v.toFloat(), decimals)

        private fun RemoteViews.cell(id: Int, text: String?) {
            if (text == null) setViewVisibility(id, View.GONE)
            else { setViewVisibility(id, View.VISIBLE); setTextViewText(id, text) }
        }

        private fun build(context: Context, wDp: Int, hDp: Int): RemoteViews {
            val v = RemoteViews(context.packageName, R.layout.station_widget)
            Widgets.decorate(context, v)
            val s = StationData.saved(context)
            if (s == null) {
                v.setTextViewText(R.id.place, "Estação")
                v.setTextViewText(R.id.temp, "--")
                v.setTextViewText(R.id.detail, context.getString(R.string.widget_loading))
                listOf(R.id.hum, R.id.wind, R.id.rain, R.id.press, R.id.chart, R.id.source).forEach { v.setViewVisibility(it, View.GONE) }
                return v
            }
            fun d(k: String) = if (s.isNull(k) || !s.has(k)) null else s.optDouble(k).takeUnless { it.isNaN() }

            v.setTextViewText(R.id.place, s.optString("name"))
            v.setTextViewText(R.id.reading_time, WidgetData.formatTime(s.optLong("time")))
            v.setTextViewText(R.id.temp, d("temp")?.let { "${fmt(it, 1)}°" } ?: "--")

            // Ao lado da temperatura: tendência + sensação e máx./mín. do dia (o que a fonte tiver).
            val trend = d("temp_trend")?.let { if (abs(it) < 0.05) "→ " else if (it > 0) "↑ " else "↓ " } ?: ""
            val line1 = d("feels")?.let { "${trend}sensação ${fmt(it, 1)}°" }
            val line2 = if (d("tmax") != null && d("tmin") != null)
                "máx ${d("tmax")!!.roundToInt()}° · mín ${d("tmin")!!.roundToInt()}°" else null
            v.setTextViewText(R.id.detail, listOfNotNull(line1, line2).joinToString("\n"))

            v.cell(R.id.hum, d("hum")?.let { "💧 ${fmt(it)}%" })
            v.cell(R.id.wind, d("wind")?.let { kmh ->
                if (kmh < 1) "💨 calmo"
                else "💨 ${d("wdir")?.let { COMPASS[(it / 45).roundToInt() % 8] + " " } ?: ""}${fmt(kmh)} km/h"
            })
            v.cell(R.id.rain, d("rain24")?.let { "🌧 ${fmt(it, 1)} mm" })
            v.cell(R.id.press, d("press")?.let { "⏱ ${fmt(it)} hPa" })
            v.cell(R.id.source, "${s.optString("source")} · ${fmt(d("km") ?: 0.0)} km" +
                if (s.has("rain24")) " · chuva em 24 h" else "")

            val pts = s.optJSONArray("points")
            val series = (0 until (pts?.length() ?: 0)).map { pts!!.getJSONArray(it).let { p -> p.getLong(0) to p.getDouble(1).toFloat() } }
            if (series.size < 2 || hDp < 170) {
                v.setViewVisibility(R.id.chart, View.GONE)
            } else {
                v.setViewVisibility(R.id.chart, View.VISIBLE)
                v.setImageViewBitmap(
                    R.id.chart,
                    Charts.line(context, series, wDp - 24, 48, WARM, 4f) { "${it.roundToInt()}°" },
                )
            }
            return v
        }
    }
}
