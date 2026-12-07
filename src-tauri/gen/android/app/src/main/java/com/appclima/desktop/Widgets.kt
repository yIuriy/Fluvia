package com.appclima.desktop

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.widget.RemoteViews

/** O que todos os widgets de tela inicial compartilham: lista de tipos, fundo e toque para abrir o app. */
object Widgets {
    /** Ids de um tipo de widget na tela inicial. */
    fun ids(context: Context, cls: Class<*>): IntArray =
        AppWidgetManager.getInstance(context).getAppWidgetIds(ComponentName(context, cls))

    /** Todos os widgets do Fluvia na tela inicial, de qualquer tipo. */
    fun allIds(context: Context): IntArray =
        FluviaWidget.ids(context) + ids(context, WeekWidget::class.java) + ids(context, RiverWidget::class.java) +
            ids(context, StationWidget::class.java) + ids(context, RadarWidget::class.java)

    /** Redesenha todos os widgets com os dados guardados (chamado após cada busca). */
    fun updateAll(context: Context) {
        FluviaWidget.updateAll(context)
        WeekWidget.updateAll(context)
        RiverWidget.updateAll(context)
        StationWidget.updateAll(context)
        RadarWidget.updateAll(context)
    }

    /** Tamanho que o launcher deu ao widget, em dp (largura mínima e altura máxima, em retrato). */
    fun sizeDp(manager: AppWidgetManager, id: Int, defW: Int, defH: Int): Pair<Int, Int> {
        val o = manager.getAppWidgetOptions(id)
        val w = o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, defW).takeIf { it > 0 } ?: defW
        val h = o.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, defH).takeIf { it > 0 } ?: defH
        return w to h
    }

    /** Fundo "vidro" com a opacidade das Configurações e toque abrindo o app. */
    fun decorate(context: Context, v: RemoteViews) {
        v.setInt(R.id.widget_bg, "setImageAlpha", WidgetData.opacity(context) * 255 / 100)
        val open = PendingIntent.getActivity(
            context, 0, Intent(context, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        v.setOnClickPendingIntent(R.id.widget_root, open)
    }
}
