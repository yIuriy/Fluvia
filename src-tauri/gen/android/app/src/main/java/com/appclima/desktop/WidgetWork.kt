package com.appclima.desktop

import android.content.Context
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
import java.util.concurrent.TimeUnit

/** Busca os dados do widget em segundo plano (o Android agenda; funciona com o app fechado). */
class WidgetWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result = withContext(Dispatchers.IO) {
        WidgetData.refresh(applicationContext)
        Widgets.updateAll(applicationContext)
        Result.success()
    }
}

object WidgetWork {
    private const val PERIODIC = "fluvia-widget-periodic"
    private const val NOW = "fluvia-widget-now"

    private val online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

    /** Atualização a cada 30 min enquanto houver widget na tela inicial. */
    fun schedule(context: Context) {
        val req = PeriodicWorkRequestBuilder<WidgetWorker>(30, TimeUnit.MINUTES).setConstraints(online).build()
        WorkManager.getInstance(context).enqueueUniquePeriodicWork(PERIODIC, ExistingPeriodicWorkPolicy.KEEP, req)
    }

    /** Atualiza já (ex.: ao adicionar o widget ou ao sair do app depois de mudar as configurações). */
    fun refreshNow(context: Context) {
        val req = OneTimeWorkRequestBuilder<WidgetWorker>().setConstraints(online).build()
        WorkManager.getInstance(context).enqueueUniqueWork(NOW, ExistingWorkPolicy.REPLACE, req)
    }

    /** Só para a atualização quando o último widget (de qualquer tipo) sai da tela. */
    fun cancel(context: Context) {
        if (hasWidgets(context)) return
        WorkManager.getInstance(context).cancelUniqueWork(PERIODIC)
    }

    fun hasWidgets(context: Context) = Widgets.allIds(context).isNotEmpty()
}
