package com.appclima.desktop

import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.os.Bundle
import android.view.View
import android.widget.RemoteViews

/**
 * Widget "Rio": nível atual, tendência e gráfico das últimas 48 h.
 * Widgets não têm componente de gráfico; ele é desenhado num Bitmap do tamanho do widget.
 */
class RiverWidget : AppWidgetProvider() {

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
        private const val TEXT = 0xFFF3EEDF.toInt()
        private const val WARN = 0xFFE67819.toInt()
        private const val DANGER = 0xFFE20228.toInt()
        private const val SKY = 0xFF8CC3E3.toInt()

        fun updateAll(context: Context) {
            val ids = Widgets.ids(context, RiverWidget::class.java)
            if (ids.isNotEmpty()) render(context, AppWidgetManager.getInstance(context), ids)
        }

        private fun render(context: Context, manager: AppWidgetManager, ids: IntArray) {
            for (id in ids) {
                val (w, h) = Widgets.sizeDp(manager, id, 250, 180)
                manager.updateAppWidget(id, build(context, w, h))
            }
        }

        private fun build(context: Context, wDp: Int, hDp: Int): RemoteViews {
            val v = RemoteViews(context.packageName, R.layout.river_widget)
            Widgets.decorate(context, v)
            val p = context.getSharedPreferences(WidgetData.PREFS, Context.MODE_PRIVATE)

            if (!p.getBoolean("has_river", false)) {
                v.setTextViewText(R.id.river_name, "Rio")
                v.setTextViewText(R.id.level, "")
                v.setTextViewText(R.id.trend, context.getString(R.string.widget_no_station))
                v.setTextViewText(R.id.reading_time, "")
                v.setViewVisibility(R.id.chart, View.GONE)
                return v
            }
            v.setTextViewText(R.id.river_name, p.getString("river_name", "Rio"))
            if (!p.contains("level")) {
                v.setTextViewText(R.id.level, "--")
                v.setTextViewText(R.id.trend, context.getString(R.string.widget_loading))
                v.setTextViewText(R.id.reading_time, "")
                v.setViewVisibility(R.id.chart, View.GONE)
                return v
            }

            val status = p.getString("status", "ok")
            val color = when (status) { "flood" -> DANGER; "alert" -> WARN; else -> TEXT }
            v.setTextViewText(R.id.level, WidgetData.formatLevel(p.getFloat("level", 0f)))
            v.setTextColor(R.id.level, color)
            v.setTextViewText(
                R.id.trend,
                when (status) {
                    "flood" -> "INUNDAÇÃO"
                    "alert" -> "ALERTA"
                    else -> WidgetData.trendText(p.getFloat("trend", 0f))
                },
            )
            v.setTextViewText(R.id.reading_time, "48 h · " + WidgetData.formatTime(p.getLong("reading", 0)))

            // Gráfico com altura fixa (72 dp, igual ao layout): o cartão abraça o conteúdo.
            // Em widget baixo (1 linha) não cabe; aí fica só o nível.
            val chartW = wDp - 24
            val chartH = 72
            val series = WidgetData.series(context)
            if (series.size < 2 || hDp < 140) {
                v.setViewVisibility(R.id.chart, View.GONE)
            } else {
                v.setViewVisibility(R.id.chart, View.VISIBLE)
                val alert = if (p.contains("alert_cm")) p.getFloat("alert_cm", 0f) else null
                val flood = if (p.contains("flood_cm")) p.getFloat("flood_cm", 0f) else null
                val limits = listOfNotNull(alert?.let { it to WARN }, flood?.let { it to DANGER })
                // Faixa mínima de 10 cm: rio parado não vira um zigue-zague exagerado.
                v.setImageViewBitmap(
                    R.id.chart,
                    Charts.line(context, series, chartW, chartH, SKY, 10f, limits) { WidgetData.formatNumber(it / 100f, 2) },
                )
            }
            return v
        }
    }
}
