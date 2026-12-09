package org.ciup.wifi

import android.app.job.JobParameters
import android.app.job.JobService
import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import java.util.concurrent.Executors

class WifiAuthJobService : JobService() {

    companion object {
        private val executor = Executors.newSingleThreadExecutor()
    }

    override fun onStartJob(params: JobParameters): Boolean {
        val appCtx = applicationContext
        executor.execute {
            try {
                WifiTriggerManager.registerNetworkCallbackOnly(appCtx)
                val cm = appCtx.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
                val targetNet = findWifiNetwork(cm)
                if (targetNet != null) {
                    val caps = cm.getNetworkCapabilities(targetNet)
                    val hasCaptive = caps?.hasCapability(NetworkCapabilities.NET_CAPABILITY_CAPTIVE_PORTAL) == true
                    val isValidated = caps?.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) == true
                    val gateways = WifiTriggerManager.extractGateways(cm, targetNet)
                    val prefs = appCtx.getSharedPreferences(WifiTriggerManager.PREFS_NAME, Context.MODE_PRIVATE)
                    if (isValidated && !hasCaptive && !WifiTriggerManager.isCiupGateway(gateways, prefs)) {
                        return@execute
                    }
                    WifiTriggerManager.handleCaptiveNetwork(appCtx, targetNet, forceUserInitiated = false)
                }
            } finally {
                jobFinished(params, false)
            }
        }
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean = false

    private fun findWifiNetwork(cm: ConnectivityManager): Network? {
        return try {
            @Suppress("DEPRECATION")
            val wifiNets = cm.allNetworks.filter { net ->
                cm.getNetworkCapabilities(net)?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true
            }
            wifiNets.firstOrNull { net ->
                val caps = cm.getNetworkCapabilities(net)
                caps?.hasCapability(NetworkCapabilities.NET_CAPABILITY_CAPTIVE_PORTAL) == true ||
                    caps?.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) != true
            } ?: wifiNets.firstOrNull()
        } catch (_: Exception) {
            null
        }
    }
}
