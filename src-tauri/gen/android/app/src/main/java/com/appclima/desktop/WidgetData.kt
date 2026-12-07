package com.appclima.desktop

import android.content.Context
import android.util.Log
import android.util.Xml
import org.json.JSONObject
import org.xmlpull.v1.XmlPullParser
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * Dados do widget de tela inicial, buscados pelo próprio widget (o app pode estar fechado).
 * Lê o mesmo config.json do app (local, estação do rio, cotas) e consulta as mesmas fontes:
 * Open-Meteo (clima) e telemetria da ANA (nível do rio). O resultado fica em SharedPreferences;
 * se uma fonte falhar, o widget continua mostrando a última leitura boa.
 */
object WidgetData {
    private const val TAG = "FluviaWidget"
    const val PREFS = "fluvia_widget"
    private const val USER_AGENT = "Fluvia/0.3 (widget Android)"

    private data class RiverCfg(val code: String, val name: String, val alertCm: Double?, val floodCm: Double?)
    private data class Config(val place: String, val lat: Double, val lon: Double, val river: RiverCfg?)

    /** O Tauri grava o config.json na pasta de dados do app (Context.dataDir) no Android. */
    private fun readConfig(ctx: Context): Config? = try {
        val json = JSONObject(File(ctx.dataDir, "config.json").readText())
        val loc = json.getJSONObject("location")
        val river = json.optJSONObject("river")?.let {
            RiverCfg(
                code = it.getString("code"),
                name = it.optString("river").ifBlank { it.optString("name") },
                alertCm = it.optNullableDouble("alert_cm"),
                floodCm = it.optNullableDouble("flood_cm"),
            )
        }
        Config(loc.getString("name"), loc.getDouble("lat"), loc.getDouble("lon"), river)
    } catch (e: Exception) {
        Log.w(TAG, "config.json indisponível: $e")
        null
    }

    /** Opacidade do fundo do widget (0–100), escolhida nas Configurações do app. Padrão 55. */
    fun opacity(ctx: Context): Int = try {
        JSONObject(File(ctx.dataDir, "config.json").readText()).optInt("widget_opacity", 55).coerceIn(0, 100)
    } catch (e: Exception) {
        55
    }

    private fun JSONObject.optNullableDouble(key: String): Double? =
        if (isNull(key) || !has(key)) null else optDouble(key).takeUnless { it.isNaN() }

    private fun get(url: String): String {
        val conn = URL(url).openConnection() as HttpURLConnection
        conn.connectTimeout = 15_000
        conn.readTimeout = 30_000
        conn.setRequestProperty("User-Agent", USER_AGENT)
        try {
            if (conn.responseCode !in 200..299) throw IllegalStateException("HTTP ${conn.responseCode}")
            return conn.inputStream.bufferedReader().use { it.readText() }
        } finally {
            conn.disconnect()
        }
    }

    /** Busca clima e rio e guarda o resultado. Cada fonte é independente: uma falha não apaga a outra. */
    fun refresh(ctx: Context) {
        val cfg = readConfig(ctx) ?: return
        val prefs = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val edit = prefs.edit().putString("place", cfg.place)

        try {
            val body = get(
                "https://api.open-meteo.com/v1/forecast?latitude=${cfg.lat}&longitude=${cfg.lon}" +
                    "&current=temperature_2m,apparent_temperature,weather_code" +
                    "&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max" +
                    "&forecast_days=7&timezone=auto"
            )
            val root = JSONObject(body)
            val cur = root.getJSONObject("current")
            // Previsão de 7 dias para o widget Semana (mesma requisição, sem custo extra).
            edit.putString("daily", root.getJSONObject("daily").toString())
            edit.putFloat("temp", cur.getDouble("temperature_2m").toFloat())
                .putFloat("feels", cur.getDouble("apparent_temperature").toFloat())
                .putInt("code", cur.getInt("weather_code"))
                .putBoolean("has_weather", true)
        } catch (e: Exception) {
            Log.w(TAG, "clima: $e")
        }

        val river = cfg.river
        if (river == null) {
            edit.putBoolean("has_river", false)
        } else {
            edit.putBoolean("has_river", true).putString("river_name", river.name)
            // Estação trocada no app: descarta a leitura da estação antiga.
            if (prefs.getString("river_code", null) != river.code) {
                edit.remove("level").remove("reading").remove("series").putString("river_code", river.code)
            }
            try {
                val readings = fetchLevels(river.code)
                val (lastTime, last) = readings.last()
                val base = readings.firstOrNull { it.first.time >= lastTime.time - 6 * 3_600_000L } ?: readings.first()
                val status = when {
                    river.floodCm != null && last >= river.floodCm -> "flood"
                    river.alertCm != null && last >= river.alertCm -> "alert"
                    else -> "ok"
                }
                // Série das últimas 48 h para o gráfico do widget Rio (no máximo ~200 pontos).
                val recent = readings.filter { it.first.time >= lastTime.time - 48 * 3_600_000L }
                val step = (recent.size + 199) / 200
                val series = org.json.JSONArray()
                recent.filterIndexed { i, _ -> i % step == 0 || i == recent.lastIndex }.forEach {
                    series.put(org.json.JSONArray().put(it.first.time / 60_000).put(it.second))
                }
                edit.putString("series", series.toString())
                river.alertCm?.let { edit.putFloat("alert_cm", it.toFloat()) } ?: edit.remove("alert_cm")
                river.floodCm?.let { edit.putFloat("flood_cm", it.toFloat()) } ?: edit.remove("flood_cm")
                edit.putFloat("level", last.toFloat())
                    .putFloat("trend", (last - base.second).toFloat())
                    .putLong("reading", lastTime.time)
                    .putString("status", status)
            } catch (e: Exception) {
                Log.w(TAG, "rio: $e")
            }
        }
        edit.putLong("checked", System.currentTimeMillis()).apply()
        // Estação: a lista da Defesa Civil é grande, então só busca se o widget estiver na tela.
        val station = if (Widgets.ids(ctx, StationWidget::class.java).isEmpty()) "sem widget"
        else if (StationData.refresh(ctx, cfg.lat, cfg.lon)) "ok (${StationData.saved(ctx)?.optString("source")})"
        else "sem dados"
        val radar = if (Widgets.ids(ctx, RadarWidget::class.java).isEmpty()) "sem widget"
        else if (RadarWidget.fetch(ctx, cfg.lat, cfg.lon)) "ok" else "sem dados"
        // Também registra o tamanho dos widgets: ajuda a ajustar a escala sem print da tela.
        val mgr = android.appwidget.AppWidgetManager.getInstance(ctx)
        Widgets.allIds(ctx).forEach { id ->
            val o = mgr.getAppWidgetOptions(id)
            Log.i(
                TAG,
                "widget $id: ${o.getInt(android.appwidget.AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH)}" +
                    "×${o.getInt(android.appwidget.AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT)} dp",
            )
        }
        Log.i(
            TAG,
            "atualizado: clima=${if (prefs.getBoolean("has_weather", false)) "ok" else "sem dados"}, " +
                "rio=${if (river == null) "sem estação" else if (prefs.contains("level")) "ok" else "sem dados"}, " +
                "estação=$station, radar=$radar",
        )
    }

    /** Leituras de nível (cm) das últimas ~48 h, em ordem cronológica. Hora local de Brasília. */
    private fun fetchLevels(code: String): List<Pair<Date, Double>> {
        require(code.all { it.isDigit() }) { "código inválido" }
        val day = SimpleDateFormat("dd/MM/yyyy", Locale.ROOT)
        val now = Date()
        val start = Date(now.time - 2 * 86_400_000L)
        val xml = get(
            "https://telemetriaws1.ana.gov.br/ServiceANA.asmx/DadosHidrometeorologicos" +
                "?codEstacao=$code&dataInicio=${day.format(start)}&dataFim=${day.format(now)}"
        )
        val parse = SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.ROOT)
        val out = mutableListOf<Pair<Date, Double>>()
        val p = Xml.newPullParser()
        p.setInput(xml.reader())
        var time: String? = null
        var level: String? = null
        var tag: String? = null
        while (p.next() != XmlPullParser.END_DOCUMENT) {
            when (p.eventType) {
                XmlPullParser.START_TAG -> {
                    tag = p.name
                    if (tag == "DadosHidrometereologicos") { time = null; level = null }
                }
                XmlPullParser.TEXT -> when (tag) {
                    "DataHora" -> time = p.text.trim()
                    "Nivel" -> level = p.text.trim()
                }
                XmlPullParser.END_TAG -> {
                    if (p.name == "DadosHidrometereologicos") {
                        val t = time?.let { runCatching { parse.parse(it) }.getOrNull() }
                        val v = level?.toDoubleOrNull()
                        if (t != null && v != null) out += t to v
                    }
                    tag = null
                }
            }
        }
        if (out.isEmpty()) throw IllegalStateException("sem leituras de nível")
        return out.sortedBy { it.first.time }
    }

    /** Série de nível guardada: pares (hora em ms, nível em cm), em ordem cronológica. */
    fun series(ctx: Context): List<Pair<Long, Float>> = try {
        val a = org.json.JSONArray(ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("series", null) ?: "[]")
        (0 until a.length()).map { a.getJSONArray(it).let { p -> p.getLong(0) * 60_000 to p.getDouble(1).toFloat() } }
    } catch (e: Exception) {
        emptyList()
    }

    /** Um dia da previsão, já pronto para o widget Semana. */
    data class Day(val label: String, val code: Int, val max: Int, val min: Int, val rain: Int?)

    /** Dias guardados pela última atualização (vazio se ainda não houver). O primeiro é "Hoje". */
    fun days(ctx: Context): List<Day> = try {
        val d = JSONObject(ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("daily", null) ?: return emptyList())
        val time = d.getJSONArray("time")
        val parse = SimpleDateFormat("yyyy-MM-dd", Locale.ROOT)
        val name = SimpleDateFormat("EEE", ptBR)
        val today = parse.format(Date())
        val rain = d.optJSONArray("precipitation_probability_max")
        (0 until time.length()).mapNotNull { i ->
            val date = time.getString(i)
            if (date < today) return@mapNotNull null // previsão antiga: pula os dias que já passaram
            Day(
                label = if (date == today) "Hoje"
                else name.format(parse.parse(date)!!).trimEnd('.').replaceFirstChar { it.uppercase() },
                code = d.getJSONArray("weather_code").getInt(i),
                max = d.getJSONArray("temperature_2m_max").getDouble(i).roundToInt(),
                min = d.getJSONArray("temperature_2m_min").getDouble(i).roundToInt(),
                rain = rain?.takeUnless { it.isNull(i) }?.getInt(i),
            )
        }
    } catch (e: Exception) {
        Log.w(TAG, "previsão guardada inválida: $e")
        emptyList()
    }

    // ---------- Textos para o widget ----------

    private val WMO = mapOf(
        0 to ("☀️" to "Céu limpo"), 1 to ("🌤️" to "Poucas nuvens"), 2 to ("⛅" to "Parcialmente nublado"),
        3 to ("☁️" to "Nublado"), 45 to ("☁️" to "Neblina"), 48 to ("☁️" to "Neblina"), // 🌫️ vira um quadrado em alguns celulares
        51 to ("🌦️" to "Garoa fraca"), 53 to ("🌦️" to "Garoa"), 55 to ("🌦️" to "Garoa forte"),
        61 to ("🌧️" to "Chuva fraca"), 63 to ("🌧️" to "Chuva"), 65 to ("🌧️" to "Chuva forte"),
        80 to ("🌦️" to "Pancadas fracas"), 81 to ("🌧️" to "Pancadas de chuva"), 82 to ("⛈️" to "Pancadas fortes"),
        95 to ("⛈️" to "Trovoada"), 96 to ("⛈️" to "Trovoada com granizo"), 99 to ("⛈️" to "Trovoada com granizo"),
    )

    fun weatherIcon(code: Int) = WMO[code]?.first ?: "🌡️"
    fun weatherLabel(code: Int) = WMO[code]?.second ?: "Tempo"

    private val ptBR = Locale("pt", "BR")
    fun formatLevel(cm: Float) = String.format(ptBR, "%.2f m", cm / 100f)
    fun formatNumber(v: Float, decimals: Int): String = String.format(ptBR, "%.${decimals}f", v)
    fun formatTime(ms: Long): String = SimpleDateFormat("HH:mm", ptBR).format(Date(ms))

    /** Versão curta para a faixa compacta: "→ estável", "↑ 4 cm", "↓ 3 cm" (sempre em 6 h). */
    fun trendShort(cm: Float): String {
        val n = abs(cm).roundToInt()
        return when {
            abs(cm) < 2f -> "→ estável"
            cm > 0 -> "↑ $n cm"
            else -> "↓ $n cm"
        }
    }

    fun trendText(cm: Float): String {
        val n = abs(cm).roundToInt()
        return when {
            abs(cm) < 2f -> "→ estável em 6 h"
            cm > 0 -> "↑ subindo $n cm em 6 h"
            else -> "↓ descendo $n cm em 6 h"
        }
    }
}
