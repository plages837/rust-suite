package com.rustremote.app

data class PcTarget(
    val name: String,
    val host: String,
    val port: Int,
    val pin: String,
) {
    val baseUrl: String get() = "http://$host:$port"
    val key: String get() = "$host:$port"
}

data class DiscoveredPc(
    val name: String,
    val ip: String,
    val port: Int,
    val version: String,
)

data class PcStatus(
    val hostname: String,
    val cpuPercent: Double,
    val ramUsedGb: Double,
    val ramTotalGb: Double,
    val ramPercent: Double,
    val uptimeSecs: Long,
    val onAc: Boolean,
    val batteryPercent: Int?,
    val foregroundTitle: String,
    val appsCount: Int,
    val scheduledPower: String?,
)

data class DesktopApp(
    val hwnd: Long,
    val pid: Int,
    val title: String,
    val exeName: String,
    val memMb: Double,
)

data class ProcEntry(
    val pid: Int,
    val name: String,
    val memMb: Double,
    val threads: Int,
)

data class AppsSnapshot(
    val windows: List<DesktopApp>,
    val processes: List<ProcEntry>,
)

sealed class ApiResult<out T> {
    data class Ok<T>(val value: T) : ApiResult<T>()
    data class Err(val message: String, val unauthorized: Boolean = false) : ApiResult<Nothing>()
}
