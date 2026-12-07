package com.appclima.desktop

import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.os.Bundle
import android.util.TypedValue
import android.widget.RemoteViews

/**
 * Widget "Semana": previsão dos próximos dias em colunas (dia, ícone, máxima, mínima, chuva).
 * Usa a previsão que WidgetData guardou; quantos dias cabem depende da largura do widget.
 */
class WeekWidget : AppWidgetProvider() {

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
        private const val COLUMN_DP = 50 // largura mínima confortável de uma coluna

        fun updateAll(context: Context) {
            val ids = Widgets.ids(context, WeekWidget::class.java)
            if (ids.isNotEmpty()) render(context, AppWidgetManager.getInstance(context), ids)
        }

        private fun render(context: Context, manager: AppWidgetManager, ids: IntArray) {
            for (id in ids) {
                val (w, h) = Widgets.sizeDp(manager, id, 250, 180)
                manager.updateAppWidget(id, build(context, w, h))
            }
        }

        private fun build(context: Context, wDp: Int, hDp: Int): RemoteViews {
            val v = RemoteViews(context.packageName, R.layout.week_widget)
            Widgets.decorate(context, v)
            val sp = TypedValue.COMPLEX_UNIT_SP
            // Desenhado para 4×2 (~150 dp de altura útil); cresce ou encolhe um pouco com o widget.
            val s = (hDp / 170f).coerceIn(0.8f, 1.3f)
            v.setTextViewTextSize(R.id.place, sp, 12f * s)
            v.setTextViewTextSize(R.id.subtitle, sp, 10f * s)

            val prefs = context.getSharedPreferences(WidgetData.PREFS, Context.MODE_PRIVATE)
            v.setTextViewText(R.id.place, prefs.getString("place", "Fluvia"))
            v.removeAllViews(R.id.days)

            val days = WidgetData.days(context)
            if (days.isEmpty()) {
                v.setTextViewText(R.id.subtitle, context.getString(R.string.widget_loading))
                return v
            }
            val n = (wDp / COLUMN_DP).coerceIn(3, 7).coerceAtMost(days.size)
            v.setTextViewText(R.id.subtitle, "$n dias")
            for (d in days.take(n)) {
                val cell = RemoteViews(context.packageName, R.layout.week_day)
                cell.setTextViewText(R.id.day, d.label)
                cell.setTextViewText(R.id.icon, WidgetData.weatherIcon(d.code))
                cell.setTextViewText(R.id.max, "${d.max}°")
                cell.setTextViewText(R.id.min, "${d.min}°")
                // Chance de chuva só quando relevante, para não poluir.
                cell.setTextViewText(R.id.rain, d.rain?.takeIf { it >= 20 }?.let { "💧$it%" } ?: "")
                cell.setTextViewTextSize(R.id.day, sp, 11f * s)
                cell.setTextViewTextSize(R.id.icon, sp, 18f * s)
                cell.setTextViewTextSize(R.id.max, sp, 14f * s)
                cell.setTextViewTextSize(R.id.min, sp, 12f * s)
                cell.setTextViewTextSize(R.id.rain, sp, 9f * s)
                v.addView(R.id.days, cell)
            }
            return v
        }
    }
}
