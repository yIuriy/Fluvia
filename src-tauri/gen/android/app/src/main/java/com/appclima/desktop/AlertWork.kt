package com.appclima.desktop

import android.app.ActivityManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import android.util.Log
import android.webkit.JavascriptInterface
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.util.concurrent.TimeUnit

/** Regras de alerta em Rust (avisos.rs), as mesmas do PC. Funcionam sem a tela do app. */
object Background {
    init {
        System.loadLibrary("appclima_lib")
    }

    /** Consulta as fontes (pode levar minutos) e devolve os avisos a mostrar, em JSON. */
    @JvmStatic external fun check(dir: String, unmetered: Boolean): String?

    @JvmStatic external fun setUnmetered(on: Boolean)
}

/** Verifica alertas e o rio em segundo plano, com o app fechado. */
class AlertWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result = withContext(Dispatchers.IO) {
        val ctx = applicationContext
        // Sem permissão, não registra nada como avisado: os alertas chegam quando ela for dada.
        if (!NotificationManagerCompat.from(ctx).areNotificationsEnabled()) return@withContext Result.success()
        if (File(ctx.dataDir, "testar_aviso").delete()) {
            Notices.show(ctx, "teste", Notices.ALERTS, "Teste do Fluvia", "Os avisos chegam com o app fora da tela. Isto não é um alerta.")
        }
        try {
            val start = System.currentTimeMillis()
            val out = JSONObject(Background.check(ctx.dataDir.path, AlertWork.unmetered(ctx)) ?: "{}")
            val list = out.optJSONArray("notices")
            for (i in 0 until (list?.length() ?: 0)) {
                val n = list!!.getJSONObject(i)
                Notices.show(ctx, n.getString("key"), n.getString("channel"), n.getString("title"), n.getString("body"))
            }
            File(ctx.dataDir, "avisos_pendentes.json").delete()
            val ok = out.optBoolean("ok", true)
            Log.i("FluviaAvisos", "${if (ok) "verificado" else "sem resposta"} em ${(System.currentTimeMillis() - start) / 1000} s, ${list?.length() ?: 0} avisos")
            val status = out.optJSONObject("status")
            if (status != null) {
                Notices.show(ctx, Notices.STATUS, Notices.STATUS, status.getString("title"), status.getString("body"))
            } else if (!out.optBoolean("keep")) {
                NotificationManagerCompat.from(ctx).cancel(Notices.STATUS, 1)
            }
            // Nenhuma fonte respondeu: tenta de novo logo, em vez de esperar 30 min.
            if (!ok && runAttemptCount < 3) return@withContext Result.retry()
        } catch (e: Exception) {
            Log.w("FluviaAvisos", "verificação falhou: $e")
        }
        Result.success()
    }
}

object AlertWork {
    private val online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

    /** A cada 30 min; o Android pode atrasar com o celular parado. */
    fun schedule(context: Context) {
        val req = PeriodicWorkRequestBuilder<AlertWorker>(30, TimeUnit.MINUTES).setConstraints(online).build()
        WorkManager.getInstance(context)
            .enqueueUniquePeriodicWork("fluvia-avisos-periodic", ExistingPeriodicWorkPolicy.KEEP, req)
    }

    /** Ao sair do app: aplica configurações novas e o aviso de teste. */
    fun checkNow(context: Context) {
        val req = OneTimeWorkRequestBuilder<AlertWorker>().setConstraints(online).build()
        WorkManager.getInstance(context).enqueueUniqueWork("fluvia-avisos-now", ExistingWorkPolicy.REPLACE, req)
    }

    fun unmetered(context: Context): Boolean {
        val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        return cm.activeNetwork != null && !cm.isActiveNetworkMetered
    }
}

/** Estado da bateria para o Painel (window.FluviaPower). */
class PowerBridge(private val context: Context) {
    /** O Android está impedindo o Fluvia de usar a internet com o app fechado? */
    @JavascriptInterface
    fun blocked(): Boolean {
        val power = context.getSystemService(Context.POWER_SERVICE) as PowerManager
        val activity = context.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
        val restricted = Build.VERSION.SDK_INT >= Build.VERSION_CODES.P && activity.isBackgroundRestricted
        return restricted || (power.isPowerSaveMode && !power.isIgnoringBatteryOptimizations(context.packageName))
    }

    /** Abre a tela do Fluvia nas configurações do Android, onde fica "Bateria". */
    @JavascriptInterface
    fun openSettings() {
        val uri = Uri.fromParts("package", context.packageName, null)
        context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, uri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }
}

object Notices {
    const val ALERTS = "alertas"
    const val STATUS = "nivel"

    /** Um canal por tipo: no Android dá para silenciar um sem perder os outros. */
    fun createChannels(ctx: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = ctx.getSystemService(NotificationManager::class.java)
        fun add(id: String, name: String, importance: Int, about: String) =
            manager.createNotificationChannel(NotificationChannel(id, name, importance).apply { description = about })
        add(ALERTS, "Alertas climáticos", NotificationManager.IMPORTANCE_HIGH, "INMET, CEMADEN e Defesa Civil")
        add("rio", "Rio subindo", NotificationManager.IMPORTANCE_HIGH, "Cota atingida ou subida rápida")
        add("info", "Rio sem leitura", NotificationManager.IMPORTANCE_LOW, "A estação parou de enviar o nível")
        add(STATUS, "Nível do rio agora", NotificationManager.IMPORTANCE_LOW, "Notificação fixa e silenciosa")
    }

    /** A mesma `key` substitui a notificação anterior. */
    fun show(ctx: Context, key: String, channel: String, title: String, body: String) {
        createChannels(ctx)
        val open = PendingIntent.getActivity(
            ctx, 0, Intent(ctx, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val fixed = channel == STATUS
        val quiet = fixed || channel == "info"
        val n = NotificationCompat.Builder(ctx, channel)
            .setSmallIcon(R.drawable.ic_aviso)
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setContentIntent(open)
            .setAutoCancel(!fixed)
            .setOngoing(fixed)
            .setOnlyAlertOnce(fixed)
            .setPriority(if (quiet) NotificationCompat.PRIORITY_LOW else NotificationCompat.PRIORITY_HIGH)
            .build()
        try {
            NotificationManagerCompat.from(ctx).notify(key, 1, n)
        } catch (e: SecurityException) {
            Log.w("FluviaAvisos", "sem permissão para notificar")
        }
    }
}
