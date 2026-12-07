package com.appclima.desktop

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Shader
import android.util.TypedValue

/** Gráficos dos widgets. RemoteViews não tem componente de gráfico: desenhamos num Bitmap. */
object Charts {
    private const val TEXT = 0xFFF3EEDF.toInt()

    /**
     * Linha com área preenchida, ponto na última leitura e os valores mín./máx. à direita.
     * [limits] (valor, cor) viram linhas tracejadas quando estão perto da faixa dos dados.
     * [minSpan] evita que variação pequena vire um zigue-zague exagerado.
     */
    fun line(
        context: Context,
        series: List<Pair<Long, Float>>,
        wDp: Int,
        hDp: Int,
        color: Int,
        minSpan: Float,
        limits: List<Pair<Float, Int>> = emptyList(),
        label: (Float) -> String,
    ): Bitmap {
        val dm = context.resources.displayMetrics
        val d = dm.density
        val sp = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 1f, dm)
        val bmp = Bitmap.createBitmap((wDp * d).toInt().coerceAtLeast(1), (hDp * d).toInt().coerceAtLeast(1), Bitmap.Config.ARGB_8888)
        val c = Canvas(bmp)
        val text = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            this.color = 0xB3F3EEDF.toInt()
            textSize = 9 * sp
            setShadowLayer(3 * d, 0f, d, 0x99000000.toInt())
        }

        var lo = series.minOf { it.second }
        var hi = series.maxOf { it.second }
        val span0 = maxOf(hi - lo, minSpan)
        val near = limits.filter { it.first <= hi + span0 / 2 && it.first >= lo - span0 / 2 }
        near.forEach { lo = minOf(lo, it.first); hi = maxOf(hi, it.first) }
        if (hi - lo < minSpan) { val mid = (hi + lo) / 2; lo = mid - minSpan / 2; hi = mid + minSpan / 2 }

        val hiText = label(hi)
        val loText = label(lo)
        val left = 0f
        val right = bmp.width - maxOf(text.measureText(hiText), text.measureText(loText)) - 6 * d
        val top = 4 * d
        val bottom = bmp.height - 4 * d
        val t0 = series.first().first
        val t1 = series.last().first
        fun x(t: Long) = left + (right - left) * (t - t0) / maxOf(1L, t1 - t0).toFloat()
        fun y(v: Float) = bottom - (bottom - top) * (v - lo) / (hi - lo)

        val dash = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = d
            pathEffect = DashPathEffect(floatArrayOf(4 * d, 3 * d), 0f)
        }
        near.forEach { (v, col) -> dash.color = col; c.drawLine(left, y(v), right, y(v), dash) }

        val path = Path()
        series.forEachIndexed { i, (t, v) -> if (i == 0) path.moveTo(x(t), y(v)) else path.lineTo(x(t), y(v)) }
        val area = Path(path).apply {
            lineTo(x(t1), bottom)
            lineTo(x(t0), bottom)
            close()
        }
        val fadeTop = (color and 0x00FFFFFF) or 0x66000000
        val fadeBottom = color and 0x00FFFFFF
        c.drawPath(area, Paint(Paint.ANTI_ALIAS_FLAG).apply {
            shader = LinearGradient(0f, top, 0f, bottom, fadeTop, fadeBottom, Shader.TileMode.CLAMP)
        })
        c.drawPath(path, Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 2 * d
            strokeJoin = Paint.Join.ROUND
            this.color = color
        })
        val last = series.last()
        c.drawCircle(x(last.first), y(last.second), 3 * d, Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = TEXT })

        val lx = right + 4 * d
        c.drawText(hiText, lx, top + text.textSize, text)
        c.drawText(loText, lx, bottom, text)
        return bmp
    }
}
