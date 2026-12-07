package com.appclima.desktop

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.util.TypedValue
import android.widget.RemoteViews
import kotlin.math.roundToInt

/**
 * Widget de tela inicial: temperatura à esquerda, nível do rio à direita.
 * Desenha a partir do que WidgetData guardou; a busca roda no WorkManager (WidgetWork).
 */
class FluviaWidget : AppWidgetProvider() {

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        render(context, manager, ids)
        WidgetWork.schedule(context) // garante a atualização periódica (também após atualizar o app)
        WidgetWork.refreshNow(context)
    }

    /** Usuário redimensionou o widget: redesenha com o novo tamanho de texto. */
    override fun onAppWidgetOptionsChanged(
        context: Context,
        manager: AppWidgetManager,
        id: Int,
        newOptions: android.os.Bundle,
    ) = render(context, manager, intArrayOf(id))

    override fun onEnabled(context: Context) = WidgetWork.schedule(context)

    override fun onDisabled(context: Context) = WidgetWork.cancel(context)

    companion object {
        private const val TEXT = 0xFFF3EEDF.toInt()
        private const val WARN = 0xFFE67819.toInt()
        private const val DANGER = 0xFFE20228.toInt()

        fun ids(context: Context): IntArray =
            AppWidgetManager.getInstance(context)
                .getAppWidgetIds(ComponentName(context, FluviaWidget::class.java))

        /** Redesenha todos os widgets com os dados guardados. */
        fun updateAll(context: Context) {
            val ids = ids(context)
            if (ids.isNotEmpty()) render(context, AppWidgetManager.getInstance(context), ids)
        }

        /**
         * Escala dos textos pelo tamanho real que o launcher deu ao widget.
         * O layout foi desenhado para a faixa 4×1 (~250 × 60 dp). Se o usuário esticar o widget,
         * o texto cresce pouco (35% do aumento, no máximo 1,3×): widget grande demais
         * com texto gigante ficou ruim no teste.
         */
        private fun scaleFor(manager: AppWidgetManager, id: Int): Float {
            val o = manager.getAppWidgetOptions(id)
            // Em retrato, a largura é a mínima e a altura é a máxima informadas pelo launcher.
            val w = o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 250).takeIf { it > 0 } ?: 250
            val h = o.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 60).takeIf { it > 0 } ?: 60
            val ratio = minOf(w / 250f, h / 60f).coerceAtLeast(1f)
            return (1f + (ratio - 1f) * 0.35f).coerceAtMost(1.3f)
        }

        private fun setSizes(v: RemoteViews, s: Float) {
            val sp = TypedValue.COMPLEX_UNIT_SP
            v.setTextViewTextSize(R.id.icon, sp, 20f * s)
            v.setTextViewTextSize(R.id.temp, sp, 28f * s)
            v.setTextViewTextSize(R.id.place, sp, 12f * s)
            v.setTextViewTextSize(R.id.condition, sp, 11f * s)
            v.setTextViewTextSize(R.id.river_name, sp, 12f * s)
            v.setTextViewTextSize(R.id.level, sp, 20f * s)
            v.setTextViewTextSize(R.id.trend, sp, 11f * s)
            v.setTextViewTextSize(R.id.reading_time, sp, 10f * s)
        }

        private fun render(context: Context, manager: AppWidgetManager, ids: IntArray) {
            // Cada widget pode ter um tamanho diferente na tela inicial.
            for (id in ids) manager.updateAppWidget(id, build(context, scaleFor(manager, id)))
        }

        private fun build(context: Context, scale: Float): RemoteViews {
            val p = context.getSharedPreferences(WidgetData.PREFS, Context.MODE_PRIVATE)
            val v = RemoteViews(context.packageName, R.layout.fluvia_widget)
            setSizes(v, scale)
            // Opacidade do fundo "vidro" (0 = sem fundo; os textos têm sombra para continuar legíveis).
            v.setInt(R.id.widget_bg, "setImageAlpha", WidgetData.opacity(context) * 255 / 100)
            val loading = context.getString(R.string.widget_loading)

            // Clima
            v.setTextViewText(R.id.place, p.getString("place", "Fluvia"))
            if (p.getBoolean("has_weather", false)) {
                val code = p.getInt("code", -1)
                v.setTextViewText(R.id.icon, WidgetData.weatherIcon(code))
                v.setTextViewText(R.id.temp, "${p.getFloat("temp", 0f).roundToInt()}°")
                v.setTextViewText(
                    R.id.condition,
                    "${WidgetData.weatherLabel(code)} · ${p.getFloat("feels", 0f).roundToInt()}°",
                )
            } else {
                v.setTextViewText(R.id.icon, "")
                v.setTextViewText(R.id.temp, "--")
                v.setTextViewText(R.id.condition, loading)
            }

            // Rio
            if (!p.getBoolean("has_river", false)) {
                v.setTextViewText(R.id.river_name, "Rio")
                v.setTextViewText(R.id.level, "")
                v.setTextViewText(R.id.trend, context.getString(R.string.widget_no_station))
                v.setTextViewText(R.id.reading_time, "")
            } else {
                v.setTextViewText(R.id.river_name, p.getString("river_name", "Rio"))
                if (p.contains("level")) {
                    val status = p.getString("status", "ok")
                    v.setTextViewText(R.id.level, WidgetData.formatLevel(p.getFloat("level", 0f)))
                    v.setTextColor(
                        R.id.level,
                        when (status) { "flood" -> DANGER; "alert" -> WARN; else -> TEXT },
                    )
                    // Faixa compacta: a hora vai na linha do nome; ao lado do nível, só a tendência
                    // (ou o alerta, que é mais importante).
                    v.setTextViewText(R.id.reading_time, WidgetData.formatTime(p.getLong("reading", 0)))
                    v.setTextViewText(
                        R.id.trend,
                        when (status) {
                            "flood" -> "INUNDAÇÃO"
                            "alert" -> "ALERTA"
                            else -> WidgetData.trendShort(p.getFloat("trend", 0f))
                        },
                    )
                } else {
                    v.setTextViewText(R.id.level, "--")
                    v.setTextColor(R.id.level, Color.WHITE)
                    v.setTextViewText(R.id.trend, loading)
                    v.setTextViewText(R.id.reading_time, "")
                }
            }

            // Tocar no widget abre o app.
            val open = PendingIntent.getActivity(
                context, 0, Intent(context, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            v.setOnClickPendingIntent(R.id.widget_root, open)
            return v
        }
    }
}
