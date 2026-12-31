package com.rustremote.app.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Apps
import androidx.compose.material.icons.filled.Bedtime
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.DesktopAccessDisabled
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.OpenInFull
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.PowerSettingsNew
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.RestartAlt
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.TouchApp
import androidx.compose.material.icons.filled.VolumeDown
import androidx.compose.material.icons.filled.VolumeOff
import androidx.compose.material.icons.filled.VolumeUp
import androidx.compose.material.icons.filled.Wifi
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.rustremote.app.ApiResult
import com.rustremote.app.AppsSnapshot
import com.rustremote.app.PcStatus
import com.rustremote.app.PcTarget
import com.rustremote.app.RemoteClient
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

@Composable
fun DashboardScreen(
    target: PcTarget,
    onDisconnect: () -> Unit,
) {
    val client = remember(target) { RemoteClient(target) }
    val scope = rememberCoroutineScope()
    val snack = remember { SnackbarHostState() }

    var tab by remember { mutableIntStateOf(0) }
    var status by remember { mutableStateOf<PcStatus?>(null) }
    var online by remember { mutableStateOf(true) }
    var apps by remember { mutableStateOf(AppsSnapshot(emptyList(), emptyList())) }
    var delaySecs by remember { mutableIntStateOf(0) }
    var confirmPower by remember { mutableStateOf<Pair<String, String>?>(null) }

    fun notify(msg: String) {
        scope.launch { snack.showSnackbar(msg) }
    }

    suspend fun refreshStatus() {
        when (val r = client.getStatus()) {
            is ApiResult.Ok -> {
                status = r.value
                online = true
            }
            is ApiResult.Err -> {
                online = false
                if (r.unauthorized) onDisconnect()
            }
        }
    }

    suspend fun refreshApps() {
        when (val r = client.getApps()) {
            is ApiResult.Ok -> apps = r.value
            is ApiResult.Err -> notify(r.message)
        }
    }

    LaunchedEffect(target) {
        while (true) {
            refreshStatus()
            delay(2500)
        }
    }

    LaunchedEffect(tab) {
        if (tab == 1) refreshApps()
    }

    if (confirmPower != null) {
        val (action, title) = confirmPower!!
        val suffix = if (delaySecs > 0) " через ${delaySecs / 60} мин" else ""
        AlertDialog(
            onDismissRequest = { confirmPower = null },
            title = { Text(title) },
            text = { Text("Выполнить «$title$suffix» на ${status?.hostname ?: target.name}?") },
            confirmButton = {
                Button(
                    colors = ButtonDefaults.buttonColors(containerColor = RrColors.Red),
                    onClick = {
                        confirmPower = null
                        scope.launch {
                            when (val r = client.power(action, delaySecs)) {
                                is ApiResult.Ok -> {
                                    notify(r.value)
                                    refreshStatus()
                                }
                                is ApiResult.Err -> notify(r.message)
                            }
                        }
                    },
                ) { Text("Подтвердить") }
            },
            dismissButton = {
                TextButton(onClick = { confirmPower = null }) { Text("Отмена") }
            },
        )
    }

    Scaffold(
        containerColor = RrColors.Bg,
        snackbarHost = { SnackbarHost(snack) },
        bottomBar = {
            NavigationBar(containerColor = Color(0xFF101624)) {
                NavigationBarItem(
                    selected = tab == 0,
                    onClick = { tab = 0 },
                    icon = { Icon(Icons.Default.PowerSettingsNew, null) },
                    label = { Text("Питание") },
                )
                NavigationBarItem(
                    selected = tab == 1,
                    onClick = { tab = 1 },
                    icon = { Icon(Icons.Default.Apps, null) },
                    label = { Text("Прилож.") },
                )
                NavigationBarItem(
                    selected = tab == 2,
                    onClick = { tab = 2 },
                    icon = { Icon(Icons.Default.TouchApp, null) },
                    label = { Text("Тачпад") },
                )
                NavigationBarItem(
                    selected = tab == 3,
                    onClick = { tab = 3 },
                    icon = { Icon(Icons.Default.Wifi, null) },
                    label = { Text("Связь") },
                )
            }
        },
    ) { pad ->
        Box(modifier = Modifier.fillMaxSize().padding(pad)) {
            when (tab) {
                0 -> PowerTab(
                    status = status,
                    online = online,
                    target = target,
                    delaySecs = delaySecs,
                    onSelectDelay = { delaySecs = it },
                    onPowerImmediate = { action ->
                        scope.launch {
                            when (val r = client.power(action, 0)) {
                                is ApiResult.Ok -> { notify(r.value); refreshStatus() }
                                is ApiResult.Err -> notify(r.message)
                            }
                        }
                    },
                    onPowerConfirm = { act, lbl -> confirmPower = act to lbl },
                    onMedia = { act -> scope.launch { client.media(act) } },
                )
                1 -> AppsTab(
                    apps = apps,
                    onRefresh = { scope.launch { refreshApps() } },
                    onFocus = { hwnd -> scope.launch { client.focusApp(hwnd); notify("Окно выведено на передний план") } },
                    onClose = { hwnd -> scope.launch { client.closeApp(hwnd); delay(450); refreshApps() } },
                    onKill = { pid ->
                        scope.launch {
                            when (val r = client.killProcess(pid)) {
                                is ApiResult.Ok -> { notify(r.value); delay(450); refreshApps() }
                                is ApiResult.Err -> notify(r.message)
                            }
                        }
                    },
                    onLaunch = { key ->
                        scope.launch {
                            when (val r = client.launchApp(key)) {
                                is ApiResult.Ok -> notify(r.value)
                                is ApiResult.Err -> notify(r.message)
                            }
                        }
                    },
                )
                2 -> TouchpadTab(client = client, onNotify = ::notify)
                3 -> ConnectionTab(
                    target = target,
                    status = status,
                    online = online,
                    onRefresh = { scope.launch { refreshStatus(); notify("Обновлено") } },
                    onDisconnect = onDisconnect,
                )
            }
        }
    }
}

@Composable
private fun PowerTab(
    status: PcStatus?,
    online: Boolean,
    target: PcTarget,
    delaySecs: Int,
    onSelectDelay: (Int) -> Unit,
    onPowerImmediate: (String) -> Unit,
    onPowerConfirm: (String, String) -> Unit,
    onMedia: (String) -> Unit,
) {
    LazyColumn(
        modifier = Modifier.fillMaxSize().padding(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(16.dp))
                    .background(RrColors.Card)
                    .border(1.dp, RrColors.Border, RoundedCornerShape(16.dp))
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Box(
                        modifier = Modifier.size(9.dp).clip(CircleShape)
                            .background(if (online) RrColors.Green else RrColors.Red)
                    )
                    Text(status?.hostname ?: target.name, fontWeight = FontWeight.Bold, fontSize = 16.sp, modifier = Modifier.weight(1f))
                    Text(
                        if (status?.batteryPercent != null) "${status.batteryPercent}%" else if (status?.onAc == true) "Сеть" else "—",
                        fontSize = 12.sp,
                        color = RrColors.TextMuted,
                    )
                }
                if (!status?.foregroundTitle.isNullOrBlank()) {
                    Text(status!!.foregroundTitle, fontSize = 12.sp, color = RrColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    MetricBox("CPU", "${(status?.cpuPercent ?: 0.0).roundToInt()}%", Modifier.weight(1f))
                    MetricBox("RAM", "${(status?.ramPercent ?: 0.0).roundToInt()}%", Modifier.weight(1f))
                    MetricBox("Окна", "${status?.appsCount ?: 0}", Modifier.weight(1f))
                }
                if (status?.scheduledPower != null) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(11.dp))
                            .background(RrColors.Amber.copy(alpha = 0.16f))
                            .padding(horizontal = 12.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(status.scheduledPower, color = Color(0xFFFCD34D), fontSize = 12.sp, modifier = Modifier.weight(1f))
                        TextButton(onClick = { onPowerImmediate("cancel_shutdown") }) {
                            Text("Отменить", color = Color(0xFFFCA5A5), fontWeight = FontWeight.Bold)
                        }
                    }
                }
            }
        }

        item {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(16.dp))
                    .background(RrColors.Card)
                    .border(1.dp, RrColors.Border, RoundedCornerShape(16.dp))
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text("Таймер выключения / перезагрузки", fontSize = 12.sp, color = RrColors.TextMuted)
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    listOf(0 to "Сейчас", 900 to "15м", 1800 to "30м", 3600 to "60м").forEach { (sec, lbl) ->
                        FilterChip(
                            selected = delaySecs == sec,
                            onClick = { onSelectDelay(sec) },
                            label = { Text(lbl, fontSize = 12.sp) },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    PowerTile("Выключить", Icons.Default.PowerSettingsNew, RrColors.Red, Modifier.weight(1f)) {
                        onPowerConfirm("shutdown", "Выключение ПК")
                    }
                    PowerTile("Перезагрузка", Icons.Default.RestartAlt, RrColors.Amber, Modifier.weight(1f)) {
                        onPowerConfirm("restart", "Перезагрузка ПК")
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    PowerTile("Сон", Icons.Default.Bedtime, RrColors.Accent, Modifier.weight(1f)) {
                        onPowerImmediate("sleep")
                    }
                    PowerTile("Гибернация", Icons.Default.Computer, RrColors.Accent, Modifier.weight(1f)) {
                        onPowerConfirm("hibernate", "Гибернация ПК")
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    PowerTile("Блокировка", Icons.Default.Lock, RrColors.TextPrimary, Modifier.weight(1f)) {
                        onPowerImmediate("lock")
                    }
                    PowerTile("Выкл. экран", Icons.Default.DesktopAccessDisabled, RrColors.TextPrimary, Modifier.weight(1f)) {
                        onPowerImmediate("monitor_off")
                    }
                }
            }
        }

        item {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(16.dp))
                    .background(RrColors.Card)
                    .border(1.dp, RrColors.Border, RoundedCornerShape(16.dp))
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text("Медиа и громкость", fontSize = 12.sp, color = RrColors.TextMuted)
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    IconButton(onClick = { onMedia("prev") }) { Icon(Icons.Default.SkipPrevious, "Назад") }
                    IconButton(onClick = { onMedia("play_pause") }) { Icon(Icons.Default.PlayArrow, "Пуск/Пауза") }
                    IconButton(onClick = { onMedia("next") }) { Icon(Icons.Default.SkipNext, "Далее") }
                    IconButton(onClick = { onMedia("mute") }) { Icon(Icons.Default.VolumeOff, "Без звука") }
                    IconButton(onClick = { onMedia("vol_down") }) { Icon(Icons.Default.VolumeDown, "Тише") }
                    IconButton(onClick = { onMedia("vol_up") }) { Icon(Icons.Default.VolumeUp, "Громче") }
                }
            }
        }
    }
}

@Composable
private fun MetricBox(label: String, value: String, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(12.dp))
            .background(RrColors.CardAlt)
            .padding(vertical = 10.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(value, fontWeight = FontWeight.Bold, fontSize = 18.sp, color = RrColors.TextPrimary)
        Text(label, fontSize = 11.sp, color = RrColors.TextMuted)
    }
}

@Composable
private fun PowerTile(
    label: String,
    icon: ImageVector,
    tint: Color,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(14.dp))
            .background(tint.copy(alpha = 0.13f))
            .border(1.dp, tint.copy(alpha = 0.34f), RoundedCornerShape(14.dp))
            .clickable(onClick = onClick)
            .padding(vertical = 16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Icon(icon, contentDescription = label, tint = tint)
        Text(label, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = RrColors.TextPrimary)
    }
}

@Composable
private fun AppsTab(
    apps: AppsSnapshot,
    onRefresh: () -> Unit,
    onFocus: (Long) -> Unit,
    onClose: (Long) -> Unit,
    onKill: (Int) -> Unit,
    onLaunch: (String) -> Unit,
) {
    var subTab by remember { mutableIntStateOf(0) }
    var search by remember { mutableStateOf("") }
    val q = search.trim().lowercase()

    LazyColumn(
        modifier = Modifier.fillMaxSize().padding(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Быстрый запуск", fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                IconButton(onClick = onRefresh) { Icon(Icons.Default.Refresh, "Обновить") }
            }
            Row(
                modifier = Modifier.horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                listOf(
                    "explorer" to "Проводник",
                    "taskmgr" to "Диспетчер",
                    "harness" to "Harness",
                    "notepad" to "Блокнот",
                    "calc" to "Калькулятор",
                    "browser" to "Браузер",
                ).forEach { (id, lbl) ->
                    FilterChip(selected = false, onClick = { onLaunch(id) }, label = { Text(lbl) })
                }
            }
        }

        item {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilterChip(selected = subTab == 0, onClick = { subTab = 0 }, label = { Text("Окна (${apps.windows.size})") })
                FilterChip(selected = subTab == 1, onClick = { subTab = 1 }, label = { Text("Процессы (${apps.processes.size})") })
            }
            Spacer(Modifier.height(6.dp))
            OutlinedTextField(
                value = search,
                onValueChange = { search = it },
                placeholder = { Text("Поиск...") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
        }

        if (subTab == 0) {
            val filtered = apps.windows.filter {
                q.isEmpty() || it.title.lowercase().contains(q) || it.exeName.lowercase().contains(q)
            }
            items(filtered, key = { it.hwnd }) { app ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(13.dp))
                        .background(RrColors.Card)
                        .border(1.dp, RrColors.Border, RoundedCornerShape(13.dp))
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Text(app.title, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text("${app.exeName} · ${app.memMb} МБ", fontSize = 11.sp, color = RrColors.TextMuted)
                    }
                    IconButton(onClick = { onFocus(app.hwnd) }) { Icon(Icons.Default.OpenInFull, "Фокус", tint = RrColors.Accent) }
                    IconButton(onClick = { onClose(app.hwnd) }) { Icon(Icons.Default.Close, "Закрыть", tint = RrColors.Red) }
                }
            }
        } else {
            val filtered = apps.processes.filter { q.isEmpty() || it.name.lowercase().contains(q) }
            items(filtered, key = { it.pid }) { p ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(13.dp))
                        .background(RrColors.Card)
                        .border(1.dp, RrColors.Border, RoundedCornerShape(13.dp))
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Text(p.name, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text("PID ${p.pid} · ${p.memMb} МБ · ${p.threads} пот.", fontSize = 11.sp, color = RrColors.TextMuted)
                    }
                    TextButton(onClick = { onKill(p.pid) }) {
                        Text("Снять", color = RrColors.Red, fontWeight = FontWeight.Bold)
                    }
                }
            }
        }
    }
}

@Composable
private fun TouchpadTab(client: RemoteClient, onNotify: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    var bitmap by remember { mutableStateOf<Bitmap?>(null) }
    var autoRefresh by remember { mutableStateOf(false) }
    var textInput by remember { mutableStateOf("") }

    suspend fun loadShot() {
        when (val r = client.getScreenshotBytes()) {
            is ApiResult.Ok -> bitmap = BitmapFactory.decodeByteArray(r.value, 0, r.value.size)
            is ApiResult.Err -> {}
        }
    }

    LaunchedEffect(Unit) { loadShot() }
    LaunchedEffect(autoRefresh) {
        while (autoRefresh) {
            loadShot()
            delay(2000)
        }
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize().padding(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(16.dp))
                    .background(RrColors.Card)
                    .border(1.dp, RrColors.Border, RoundedCornerShape(16.dp))
                    .padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Экран ПК", fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                    FilterChip(
                        selected = autoRefresh,
                        onClick = { autoRefresh = !autoRefresh },
                        label = { Text(if (autoRefresh) "Авто: вкл" else "Авто 2с") },
                    )
                    IconButton(onClick = { scope.launch { loadShot() } }) {
                        Icon(if (autoRefresh) Icons.Default.Pause else Icons.Default.Refresh, "Обновить")
                    }
                }
                val bmp = bitmap
                if (bmp != null) {
                    Image(
                        bitmap = bmp.asImageBitmap(),
                        contentDescription = "Экран ПК",
                        contentScale = ContentScale.FillWidth,
                        modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)),
                    )
                } else {
                    Box(
                        modifier = Modifier.fillMaxWidth().height(150.dp).clip(RoundedCornerShape(10.dp)).background(Color.Black),
                        contentAlignment = Alignment.Center,
                    ) { Text("Нажмите ↻ для снимка экрана", color = RrColors.TextMuted, fontSize = 12.sp) }
                }
            }
        }

        item {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(210.dp)
                    .clip(RoundedCornerShape(16.dp))
                    .background(RrColors.CardAlt)
                    .border(1.dp, RrColors.Border, RoundedCornerShape(16.dp))
                    .pointerInput(Unit) {
                        detectTapGestures(onTap = { scope.launch { client.inputClick("left") } })
                    }
                    .pointerInput(Unit) {
                        var accumX = 0f
                        var accumY = 0f
                        detectDragGestures { change, dragAmount ->
                            change.consume()
                            accumX += dragAmount.x * 1.6f
                            accumY += dragAmount.y * 1.6f
                            val dx = accumX.toInt()
                            val dy = accumY.toInt()
                            if (dx != 0 || dy != 0) {
                                accumX -= dx
                                accumY -= dy
                                scope.launch { client.inputMove(dx, dy) }
                            }
                        }
                    },
                contentAlignment = Alignment.Center,
            ) {
                Text("Водите пальцем для курсора · тап = ЛКМ", color = RrColors.TextMuted, fontSize = 12.sp)
            }
        }

        item {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = { scope.launch { client.inputClick("left") } }, modifier = Modifier.weight(1f)) { Text("ЛКМ") }
                OutlinedButton(onClick = { scope.launch { client.inputClick("right") } }, modifier = Modifier.weight(1f)) { Text("ПКМ") }
                OutlinedButton(onClick = { scope.launch { client.inputScroll(120) } }, modifier = Modifier.weight(1f)) { Text("▲") }
                OutlinedButton(onClick = { scope.launch { client.inputScroll(-120) } }, modifier = Modifier.weight(1f)) { Text("▼") }
            }
            Spacer(Modifier.height(8.dp))
            Row(
                modifier = Modifier.horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                listOf("alt_f4" to "Alt+F4", "win_d" to "Win+D", "alt_tab" to "Alt+Tab", "esc" to "Esc", "space" to "Space", "enter" to "Enter").forEach { (k, lbl) ->
                    FilterChip(selected = false, onClick = { scope.launch { client.inputHotkey(k) } }, label = { Text(lbl) })
                }
            }
            Spacer(Modifier.height(8.dp))
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = textInput,
                    onValueChange = { textInput = it },
                    placeholder = { Text("Ввести текст на ПК...") },
                    singleLine = true,
                    modifier = Modifier.weight(1f),
                )
                Button(
                    onClick = {
                        val t = textInput
                        if (t.isNotEmpty()) {
                            textInput = ""
                            scope.launch { client.inputText(t); onNotify("Отправлено") }
                        }
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = RrColors.Primary),
                ) { Text("OK") }
            }
        }
    }
}

@Composable
private fun ConnectionTab(
    target: PcTarget,
    status: PcStatus?,
    online: Boolean,
    onRefresh: () -> Unit,
    onDisconnect: () -> Unit,
) {
    Column(
        modifier = Modifier.fillMaxSize().padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(16.dp))
                .background(RrColors.Card)
                .border(1.dp, RrColors.Border, RoundedCornerShape(16.dp))
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(status?.hostname ?: target.name, fontSize = 18.sp, fontWeight = FontWeight.Bold)
            Text("Адрес: ${target.baseUrl}", color = RrColors.TextMuted, fontSize = 13.sp)
            Text("Статус: ${if (online) "Подключено" else "Нет ответа"}", color = if (online) RrColors.Green else RrColors.Red, fontSize = 13.sp)
            val upMin = (status?.uptimeSecs ?: 0L) / 60L
            Text("Аптайм ПК: ${upMin / 60} ч ${upMin % 60} мин", color = RrColors.TextMuted, fontSize = 12.sp)
        }
        Button(
            onClick = onRefresh,
            colors = ButtonDefaults.buttonColors(containerColor = RrColors.Primary),
            modifier = Modifier.fillMaxWidth().height(48.dp),
        ) { Text("Проверить связь") }
        OutlinedButton(
            onClick = onDisconnect,
            modifier = Modifier.fillMaxWidth().height(48.dp),
        ) { Text("Отключиться / сменить ПК", color = RrColors.Red) }
    }
}
