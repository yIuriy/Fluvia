package com.appclima.desktop

import android.content.Context
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.asin
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * Estação meteorológica mais próxima para o widget "Estação", com a mesma regra do app:
 * Defesa Civil RS (até 80 km, com dados nas últimas 3 h) e, fora dela, METAR do aeroporto.
 * O resultado (um JSON) fica em SharedPreferences, chave "station".
 */
object StationData {
    private const val TAG = "FluviaWidget"
    private const val USER_AGENT = "Fluvia/0.3 (widget Android)"
    private const val DC_API = "https://redehidrometeorologica.defesacivil.rs.gov.br/graphql"
    private const val METAR_API = "https://aviationweather.gov/api/data"
    private const val DC_MAX_KM = 80.0
    private const val FRESH_MS = 3 * 3_600_000L

    /** Busca e guarda. Se as duas fontes falharem, mantém a última leitura boa. */
    fun refresh(ctx: Context, lat: Double, lon: Double): Boolean {
        val result = try {
            defesaCivil(ctx, lat, lon)
        } catch (e: Exception) {
            Log.w(TAG, "estação Defesa Civil: $e")
            null
        } ?: try {
            metar(lat, lon)
        } catch (e: Exception) {
            Log.w(TAG, "estação METAR: $e")
            null
        } ?: return false
        ctx.getSharedPreferences(WidgetData.PREFS, Context.MODE_PRIVATE).edit()
            .putString("station", result.toString()).apply()
        return true
    }

    fun saved(ctx: Context): JSONObject? = ctx.getSharedPreferences(WidgetData.PREFS, Context.MODE_PRIVATE)
        .getString("station", null)?.let { runCatching { JSONObject(it) }.getOrNull() }

    // ---------- Defesa Civil RS ----------

    private fun raw(ctx: Context, id: Int) = ctx.resources.openRawResource(id).use { it.readBytes().toString(Charsets.UTF_8) }

    /** A API só aceita o texto exato das consultas do site (res/raw, cópia de src-tauri/src/defesacivil). */
    private fun post(operation: String, query: String, variables: JSONObject): JSONObject {
        val conn = URL(DC_API).openConnection() as HttpURLConnection
        conn.connectTimeout = 15_000
        conn.readTimeout = 40_000
        conn.requestMethod = "POST"
        conn.doOutput = true
        conn.setRequestProperty("User-Agent", USER_AGENT)
        conn.setRequestProperty("Content-Type", "application/json")
        try {
            val payload = JSONObject().put("operationName", operation).put("query", query).put("variables", variables)
            conn.outputStream.use { it.write(payload.toString().toByteArray()) }
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream ?: throw IllegalStateException("HTTP $code")
            val body = JSONObject(stream.bufferedReader().use { it.readText() })
            body.optJSONArray("errors")?.let { throw IllegalStateException("erro da API: ${it.optJSONObject(0)?.optString("message")}") }
            return body.getJSONObject("data")
        } finally {
            conn.disconnect()
        }
    }

    private fun JSONObject.path(vararg keys: String): JSONObject? {
        var o: JSONObject? = this
        for (k in keys) o = o?.optJSONObject(k)
        return o
    }

    /** Valor numérico de um campo `{ value }` da API (null se ausente). */
    private fun JSONObject?.num(vararg keys: String): Double? {
        val o = this?.path(*keys) ?: return null
        return if (o.isNull("value")) null else o.optDouble("value").takeUnless { it.isNaN() }
    }

    private fun defesaCivil(ctx: Context, lat: Double, lon: Double): JSONObject? {
        val list = post("Tags_data", raw(ctx, R.raw.dc_tags), JSONObject())
            .path("tags_data")?.optJSONArray("qualle_meteorologia") ?: return null
        val now = System.currentTimeMillis()
        var best: JSONObject? = null
        var bestKm = Double.MAX_VALUE
        for (i in 0 until list.length()) {
            val s = list.getJSONObject(i)
            if (s.path("resource", "estacao", "estado", "manutencao")?.optBoolean("value") == true) continue
            val t = parseTime(s.optString("timestamp")) ?: continue
            if (now - t > FRESH_MS) continue
            val pos = s.optJSONObject("position") ?: continue
            if (pos.isNull("latitude") || pos.isNull("longitude")) continue // estação sem posição
            val km = haversineKm(lat, lon, pos.getDouble("latitude"), pos.getDouble("longitude"))
            if (km <= DC_MAX_KM && km < bestKm) { best = s; bestKm = km }
        }
        val s = best ?: return null
        val d = s.optJSONObject("data")
        val has = s.path("filter", "relacao")
        fun hasFlag(k: String) = has?.optBoolean(k, true) ?: true
        val code = s.getString("codigo")
        val out = JSONObject()
            .put("source", "Defesa Civil RS")
            .put("name", s.optJSONObject("name")?.optString("general")?.takeIf { it.isNotBlank() } ?: code)
            .put("km", bestKm)
            .put("time", parseTime(s.optString("timestamp")))
            .putOpt("temp", d.num("temperatura", "atual"))
            .putOpt("temp_trend", d.num("temperatura", "tendencia"))
            .putOpt("tmax", d.num("temperatura", "historico", "diaatual", "maxima"))
            .putOpt("tmin", d.num("temperatura", "historico", "diaatual", "minima"))
        if (hasFlag("tem_sensacao_termica")) out.putOpt("feels", d.num("senstermica", "atual"))
        if (hasFlag("tem_umidade")) out.putOpt("hum", d.num("umidade", "atual"))
        if (hasFlag("tem_vento")) {
            out.putOpt("wind", d.num("vento", "velocidade_media")).putOpt("wdir", d.num("vento", "direcao"))
        }
        if (hasFlag("tem_pressao_atmosferica")) out.putOpt("press", d.num("pressaoatmos", "atual"))
        if (hasFlag("tem_chuva_acumulada")) out.putOpt("rain24", d.num("chuva", "acumulado", "h024"))
        // Temperatura das últimas 24 h (média por hora), para o gráfico. Falha aqui não derruba o resto.
        try {
            val fmt = SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.ROOT)
            val items = post(
                "Historic",
                raw(ctx, R.raw.dc_historic),
                JSONObject()
                    .put("stationCode", code)
                    .put("startDate", fmt.format(Date(now - 24 * 3_600_000L)))
                    .put("endDate", fmt.format(Date(now)))
                    .put("interval", "HOUR_1"),
            ).path("historic")?.optJSONArray("items")
            val pts = JSONArray()
            for (i in 0 until (items?.length() ?: 0)) {
                val it = items!!.getJSONObject(i)
                val t = parseTime(it.optString("ts")) ?: continue
                if (it.isNull("temp_media")) continue
                val v = it.optDouble("temp_media").takeUnless { v -> v.isNaN() } ?: continue
                pts.put(JSONArray().put(t).put(v))
            }
            out.put("points", pts)
        } catch (e: Exception) {
            Log.w(TAG, "histórico da estação: $e")
        }
        return out
    }

    // ---------- METAR (aeroporto) ----------

    private fun get(url: String): String {
        val conn = URL(url).openConnection() as HttpURLConnection
        conn.connectTimeout = 15_000
        conn.readTimeout = 30_000
        conn.setRequestProperty("User-Agent", USER_AGENT)
        try {
            if (conn.responseCode == 204) return "[]" // sem dados
            if (conn.responseCode !in 200..299) throw IllegalStateException("HTTP ${conn.responseCode}")
            return conn.inputStream.bufferedReader().use { it.readText() }
        } finally {
            conn.disconnect()
        }
    }

    private fun metar(lat: Double, lon: Double): JSONObject? {
        // A API recusa (HTTP 400) coordenadas com muitas casas decimais.
        fun r(x: Double) = String.format(Locale.ROOT, "%.2f", x)
        val bbox = URLEncoder.encode("${r(lat - 4)},${r(lon - 4)},${r(lat + 4)},${r(lon + 4)}", "UTF-8")
        val info = JSONArray(get("$METAR_API/stationinfo?bbox=$bbox&format=json"))
        data class Cand(val id: String, val name: String, val km: Double)
        val cands = (0 until info.length()).map { info.getJSONObject(it) }
            .filter { s -> s.optJSONArray("siteType")?.let { t -> (0 until t.length()).any { t.optString(it) == "METAR" } } == true }
            .mapNotNull { s ->
                val id = s.optString("icaoId").takeIf { it.isNotBlank() } ?: return@mapNotNull null
                Cand(id, s.optString("site"), haversineKm(lat, lon, s.getDouble("lat"), s.getDouble("lon")))
            }
            .sortedBy { it.km }
            .take(20)
        if (cands.isEmpty()) return null
        val ids = URLEncoder.encode(cands.joinToString(",") { it.id }, "UTF-8")
        val obs = JSONArray(get("$METAR_API/metar?ids=$ids&format=json&hours=24"))
        val byId = (0 until obs.length()).map { obs.getJSONObject(it) }.groupBy { it.optString("icaoId") }
        val now = System.currentTimeMillis()
        // Mais próximo que mandou boletim nas últimas 3 h.
        val c = cands.firstOrNull { c -> byId[c.id]?.any { now - it.optLong("obsTime") * 1000 < FRESH_MS } == true } ?: return null
        val list = byId.getValue(c.id).sortedBy { it.optLong("obsTime") }
        val last = list.last()
        fun JSONObject.d(k: String) = if (isNull(k) || !has(k)) null else optDouble(k).takeUnless { it.isNaN() }
        val temp = last.d("temp")
        val dewp = last.d("dewp")
        val pts = JSONArray()
        list.forEach { o -> o.d("temp")?.let { pts.put(JSONArray().put(o.optLong("obsTime") * 1000).put(it)) } }
        return JSONObject()
            .put("source", "Aeroporto ${c.id}")
            .put("name", c.name.ifBlank { c.id })
            .put("km", c.km)
            .put("time", last.optLong("obsTime") * 1000)
            .putOpt("temp", temp)
            .putOpt("hum", if (temp != null && dewp != null) humidity(temp, dewp) else null)
            .putOpt("wind", last.d("wspd")?.times(1.852)) // nós → km/h
            .putOpt("wdir", last.d("wdir"))
            .putOpt("press", last.d("altim"))
            .put("points", pts)
    }

    /** Umidade relativa (%) pela temperatura e ponto de orvalho (fórmula de Magnus). */
    private fun humidity(t: Double, td: Double): Double {
        fun e(x: Double) = exp(17.625 * x / (243.04 + x))
        return minOf(100.0, 100 * e(td) / e(t))
    }

    // ---------- Utilidades ----------

    private val TIME_FORMATS = listOf(
        "yyyy-MM-dd'T'HH:mm:ss.SSSX", "yyyy-MM-dd'T'HH:mm:ssX",
        "yyyy-MM-dd'T'HH:mm:ss.SSS", "yyyy-MM-dd'T'HH:mm:ss", "yyyy-MM-dd HH:mm:ss",
    )

    /** Datas da Defesa Civil: com fuso (Z ou ±hh:mm) ou na hora local do RS. */
    private fun parseTime(s: String?): Long? {
        if (s.isNullOrBlank()) return null
        for (f in TIME_FORMATS) {
            val p = SimpleDateFormat(f, Locale.ROOT).apply { isLenient = false }
            val pos = java.text.ParsePosition(0)
            val d = p.parse(s, pos)
            if (d != null && pos.index == s.length) return d.time
        }
        return null
    }

    private fun haversineKm(lat1: Double, lon1: Double, lat2: Double, lon2: Double): Double {
        val r = Math.toRadians(1.0)
        val a = sin((lat2 - lat1) * r / 2).pow(2) + cos(lat1 * r) * cos(lat2 * r) * sin((lon2 - lon1) * r / 2).pow(2)
        return 2 * 6371 * asin(sqrt(a))
    }
}
