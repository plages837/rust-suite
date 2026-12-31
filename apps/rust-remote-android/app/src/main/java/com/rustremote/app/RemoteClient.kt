package com.rustremote.app

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedInputStream
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.SocketTimeoutException
import java.net.URL

class RemoteClient(private val target: PcTarget) {

    private suspend fun requestJson(
        method: String,
        path: String,
        body: JSONObject? = null,
        requirePin: Boolean = true,
        timeoutMs: Int = 5000,
    ): ApiResult<JSONObject> = withContext(Dispatchers.IO) {
        var conn: HttpURLConnection? = null
        try {
            val url = URL("${target.baseUrl}$path")
            conn = (url.openConnection() as HttpURLConnection).apply {
                requestMethod = method
                connectTimeout = timeoutMs
                readTimeout = timeoutMs
                setRequestProperty("Accept", "application/json")
                if (requirePin) {
                    setRequestProperty("X-Remote-Pin", target.pin)
                }
                if (body != null) {
                    doOutput = true
                    setRequestProperty("Content-Type", "application/json; charset=utf-8")
                }
            }
            if (body != null) {
                conn.outputStream.use { os ->
                    os.write(body.toString().toByteArray(Charsets.UTF_8))
                }
            }
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val text = stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() } ?: "{}"
            val json = try { JSONObject(text) } catch (_: Exception) { JSONObject() }
            if (code == 401) {
                return@withContext ApiResult.Err("Неверный PIN-код", unauthorized = true)
            }
            if (code !in 200..299) {
                val msg = json.optString("error").ifBlank { "HTTP $code" }
                return@withContext ApiResult.Err(msg)
            }
            ApiResult.Ok(json)
        } catch (e: Exception) {
            ApiResult.Err(e.message ?: "Нет связи с ПК")
        } finally {
            conn?.disconnect()
        }
    }

    suspend fun ping(): ApiResult<String> {
        return when (val r = requestJson("GET", "/api/ping", requirePin = false, timeoutMs = 3000)) {
            is ApiResult.Ok -> ApiResult.Ok(r.value.optString("hostname", target.host))
            is ApiResult.Err -> r
        }
    }

    suspend fun getStatus(): ApiResult<PcStatus> {
        return when (val r = requestJson("GET", "/api/status")) {
            is ApiResult.Ok -> {
                val j = r.value
                val bat = if (j.isNull("battery_percent")) null else j.optInt("battery_percent")
                val sched = if (j.isNull("scheduled_power")) null else j.optString("scheduled_power").ifBlank { null }
                ApiResult.Ok(
                    PcStatus(
                        hostname = j.optString("hostname", target.name),
                        cpuPercent = j.optDouble("cpu_percent", 0.0),
                        ramUsedGb = j.optDouble("ram_used_gb", 0.0),
                        ramTotalGb = j.optDouble("ram_total_gb", 0.0),
                        ramPercent = j.optDouble("ram_percent", 0.0),
                        uptimeSecs = j.optLong("uptime_secs", 0L),
                        onAc = j.optBoolean("on_ac", true),
                        batteryPercent = bat,
                        foregroundTitle = j.optString("foreground_title", ""),
                        appsCount = j.optInt("apps_count", 0),
                        scheduledPower = sched,
                    )
                )
            }
            is ApiResult.Err -> r
        }
    }

    suspend fun getApps(): ApiResult<AppsSnapshot> {
        return when (val r = requestJson("GET", "/api/apps")) {
            is ApiResult.Ok -> {
                val wins = mutableListOf<DesktopApp>()
                val wArr = r.value.optJSONArray("windows") ?: JSONArray()
                for (i in 0 until wArr.length()) {
                    val o = wArr.getJSONObject(i)
                    wins.add(
                        DesktopApp(
                            hwnd = o.optLong("hwnd", 0L),
                            pid = o.optInt("pid", 0),
                            title = o.optString("title", ""),
                            exeName = o.optString("exe_name", ""),
                            memMb = o.optDouble("mem_mb", 0.0),
                        )
                    )
                }
                val procs = mutableListOf<ProcEntry>()
                val pArr = r.value.optJSONArray("processes") ?: JSONArray()
                for (i in 0 until pArr.length()) {
                    val o = pArr.getJSONObject(i)
                    procs.add(
                        ProcEntry(
                            pid = o.optInt("pid", 0),
                            name = o.optString("name", ""),
                            memMb = o.optDouble("mem_mb", 0.0),
                            threads = o.optInt("threads", 0),
                        )
                    )
                }
                ApiResult.Ok(AppsSnapshot(wins, procs))
            }
            is ApiResult.Err -> r
        }
    }

    suspend fun getScreenshotBytes(): ApiResult<ByteArray> = withContext(Dispatchers.IO) {
        var conn: HttpURLConnection? = null
        try {
            val url = URL("${target.baseUrl}/api/screenshot?t=${System.currentTimeMillis()}")
            conn = (url.openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = 5000
                readTimeout = 7000
                setRequestProperty("X-Remote-Pin", target.pin)
            }
            val code = conn.responseCode
            if (code !in 200..299) {
                return@withContext ApiResult.Err("HTTP $code")
            }
            val bytes = BufferedInputStream(conn.inputStream).use { it.readBytes() }
            ApiResult.Ok(bytes)
        } catch (e: Exception) {
            ApiResult.Err(e.message ?: "Ошибка снимка экрана")
        } finally {
            conn?.disconnect()
        }
    }

    suspend fun power(action: String, delaySecs: Int = 0): ApiResult<String> {
        val body = JSONObject().put("action", action).put("delay_secs", delaySecs)
        return when (val r = requestJson("POST", "/api/power", body)) {
            is ApiResult.Ok -> ApiResult.Ok(r.value.optString("message", "Готово"))
            is ApiResult.Err -> r
        }
    }

    suspend fun closeApp(hwnd: Long): ApiResult<String> {
        return when (val r = requestJson("POST", "/api/app/close", JSONObject().put("hwnd", hwnd))) {
            is ApiResult.Ok -> ApiResult.Ok(r.value.optString("message", "Окно закрыто"))
            is ApiResult.Err -> r
        }
    }

    suspend fun focusApp(hwnd: Long): ApiResult<Unit> {
        return when (val r = requestJson("POST", "/api/app/focus", JSONObject().put("hwnd", hwnd))) {
            is ApiResult.Ok -> ApiResult.Ok(Unit)
            is ApiResult.Err -> r
        }
    }

    suspend fun killProcess(pid: Int): ApiResult<String> {
        return when (val r = requestJson("POST", "/api/app/kill", JSONObject().put("pid", pid))) {
            is ApiResult.Ok -> ApiResult.Ok(r.value.optString("message", "Завершено"))
            is ApiResult.Err -> r
        }
    }

    suspend fun launchApp(appTarget: String): ApiResult<String> {
        return when (val r = requestJson("POST", "/api/app/launch", JSONObject().put("target", appTarget))) {
            is ApiResult.Ok -> ApiResult.Ok(r.value.optString("message", "Запущено"))
            is ApiResult.Err -> r
        }
    }

    suspend fun media(action: String): ApiResult<Unit> {
        return when (val r = requestJson("POST", "/api/media", JSONObject().put("action", action))) {
            is ApiResult.Ok -> ApiResult.Ok(Unit)
            is ApiResult.Err -> r
        }
    }

    suspend fun inputMove(dx: Int, dy: Int): ApiResult<Unit> {
        val body = JSONObject().put("kind", "move").put("dx", dx).put("dy", dy)
        return when (val r = requestJson("POST", "/api/input", body, timeoutMs = 1500)) {
            is ApiResult.Ok -> ApiResult.Ok(Unit)
            is ApiResult.Err -> r
        }
    }

    suspend fun inputClick(button: String): ApiResult<Unit> {
        val body = JSONObject().put("kind", "click").put("button", button)
        return when (val r = requestJson("POST", "/api/input", body)) {
            is ApiResult.Ok -> ApiResult.Ok(Unit)
            is ApiResult.Err -> r
        }
    }

    suspend fun inputScroll(delta: Int): ApiResult<Unit> {
        val body = JSONObject().put("kind", "scroll").put("delta", delta)
        return when (val r = requestJson("POST", "/api/input", body)) {
            is ApiResult.Ok -> ApiResult.Ok(Unit)
            is ApiResult.Err -> r
        }
    }

    suspend fun inputText(text: String): ApiResult<Unit> {
        val body = JSONObject().put("kind", "text").put("text", text)
        return when (val r = requestJson("POST", "/api/input", body)) {
            is ApiResult.Ok -> ApiResult.Ok(Unit)
            is ApiResult.Err -> r
        }
    }

    suspend fun inputHotkey(combo: String): ApiResult<Unit> {
        val body = JSONObject().put("kind", "hotkey").put("combo", combo)
        return when (val r = requestJson("POST", "/api/input", body)) {
            is ApiResult.Ok -> ApiResult.Ok(Unit)
            is ApiResult.Err -> r
        }
    }
}

suspend fun discoverPcsOnLan(timeoutMs: Int = 1500): List<DiscoveredPc> = withContext(Dispatchers.IO) {
    val found = LinkedHashMap<String, DiscoveredPc>()
    var sock: DatagramSocket? = null
    try {
        sock = DatagramSocket().apply {
            broadcast = true
            soTimeout = 400
        }
        val payload = "RUST_REMOTE_DISCOVER".toByteArray(Charsets.UTF_8)
        val bcast = InetAddress.getByName("255.255.255.255")
        sock.send(DatagramPacket(payload, payload.size, bcast, 8766))

        val deadline = System.currentTimeMillis() + timeoutMs
        val recvBuf = ByteArray(1024)
        while (System.currentTimeMillis() < deadline) {
            try {
                val pkt = DatagramPacket(recvBuf, recvBuf.size)
                sock.receive(pkt)
                val txt = String(pkt.data, 0, pkt.length, Charsets.UTF_8)
                val j = JSONObject(txt)
                val ip = j.optString("ip").ifBlank { pkt.address.hostAddress ?: "" }
                val port = j.optInt("port", 8765)
                if (ip.isNotBlank()) {
                    found["$ip:$port"] = DiscoveredPc(
                        name = j.optString("name", ip),
                        ip = ip,
                        port = port,
                        version = j.optString("version", "1.0"),
                    )
                }
            } catch (_: SocketTimeoutException) {
                // continue waiting until deadline
            } catch (_: Exception) {
                // ignore malformed datagram
            }
        }
    } catch (_: Exception) {
    } finally {
        sock?.close()
    }
    found.values.toList()
}

class SavedHostsStore(context: Context) {
    private val prefs = context.getSharedPreferences("rust_remote_hosts", Context.MODE_PRIVATE)

    fun loadAll(): List<PcTarget> {
        val raw = prefs.getString("hosts", "[]") ?: "[]"
        val out = mutableListOf<PcTarget>()
        try {
            val arr = JSONArray(raw)
            for (i in 0 until arr.length()) {
                val o = arr.getJSONObject(i)
                out.add(
                    PcTarget(
                        name = o.optString("name", o.optString("host")),
                        host = o.optString("host"),
                        port = o.optInt("port", 8765),
                        pin = o.optString("pin"),
                    )
                )
            }
        } catch (_: Exception) {
        }
        return out
    }

    fun save(target: PcTarget) {
        val current = loadAll().filterNot { it.key == target.key }.toMutableList()
        current.add(0, target)
        persist(current.take(10))
        prefs.edit().putString("last_key", target.key).apply()
    }

    fun remove(key: String) {
        persist(loadAll().filterNot { it.key == key })
    }

    fun loadLast(): PcTarget? {
        val lastKey = prefs.getString("last_key", null) ?: return null
        return loadAll().firstOrNull { it.key == lastKey }
    }

    fun clearLast() {
        prefs.edit().remove("last_key").apply()
    }

    private fun persist(list: List<PcTarget>) {
        val arr = JSONArray()
        list.forEach { t ->
            arr.put(
                JSONObject()
                    .put("name", t.name)
                    .put("host", t.host)
                    .put("port", t.port)
                    .put("pin", t.pin)
            )
        }
        prefs.edit().putString("hosts", arr.toString()).apply()
    }
}
