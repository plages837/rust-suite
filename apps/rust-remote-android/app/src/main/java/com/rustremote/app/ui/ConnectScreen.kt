package com.rustremote.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.WifiFind
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.rustremote.app.ApiResult
import com.rustremote.app.DiscoveredPc
import com.rustremote.app.PcTarget
import com.rustremote.app.RemoteClient
import com.rustremote.app.discoverPcsOnLan
import kotlinx.coroutines.launch

@Composable
fun ConnectScreen(
    savedHosts: List<PcTarget>,
    onConnected: (PcTarget) -> Unit,
    onDeleteHost: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var host by remember { mutableStateOf(savedHosts.firstOrNull()?.host ?: "") }
    var portStr by remember { mutableStateOf((savedHosts.firstOrNull()?.port ?: 8765).toString()) }
    var pin by remember { mutableStateOf(savedHosts.firstOrNull()?.pin ?: "") }
    var busy by remember { mutableStateOf(false) }
    var scanning by remember { mutableStateOf(false) }
    var errorMsg by remember { mutableStateOf<String?>(null) }
    var discovered by remember { mutableStateOf<List<DiscoveredPc>>(emptyList()) }

    fun tryConnect(target: PcTarget) {
        scope.launch {
            busy = true
            errorMsg = null
            val client = RemoteClient(target)
            when (val res = client.getStatus()) {
                is ApiResult.Ok -> onConnected(target.copy(name = res.value.hostname))
                is ApiResult.Err -> errorMsg = res.message
            }
            busy = false
        }
    }

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .background(RrColors.Bg)
            .padding(horizontal = 18.dp, vertical = 22.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        item {
            Column {
                Text(
                    "Rust Remote",
                    fontSize = 26.sp,
                    fontWeight = FontWeight.Bold,
                    color = RrColors.TextPrimary,
                )
                Text(
                    "Управление Windows ПК по Wi-Fi (Kotlin + Rust)",
                    fontSize = 13.sp,
                    color = RrColors.TextMuted,
                )
            }
        }

        item {
            OutlinedButton(
                onClick = {
                    scope.launch {
                        scanning = true
                        errorMsg = null
                        discovered = discoverPcsOnLan(1600)
                        if (discovered.isEmpty()) {
                            errorMsg = "ПК не найден. Убедитесь, что Rust Remote запущен и телефон в той же Wi-Fi сети."
                        }
                        scanning = false
                    }
                },
                enabled = !scanning && !busy,
                modifier = Modifier.fillMaxWidth().height(48.dp),
                shape = RoundedCornerShape(12.dp),
            ) {
                if (scanning) {
                    CircularProgressIndicator(modifier = Modifier.size(18.dp), strokeWidth = 2.dp)
                } else {
                    Icon(Icons.Default.WifiFind, contentDescription = null)
                }
                Spacer(Modifier.size(8.dp))
                Text(if (scanning) "Поиск в Wi-Fi..." else "Найти ПК в Wi-Fi")
            }
        }

        if (discovered.isNotEmpty()) {
            item {
                Text("Найденные ПК", fontSize = 12.sp, color = RrColors.TextMuted, fontWeight = FontWeight.SemiBold)
            }
            items(discovered) { pc ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(14.dp))
                        .background(RrColors.Card)
                        .border(1.dp, RrColors.Green.copy(alpha = 0.45f), RoundedCornerShape(14.dp))
                        .clickable {
                            host = pc.ip
                            portStr = pc.port.toString()
                        }
                        .padding(14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Icon(Icons.Default.Computer, contentDescription = null, tint = RrColors.Green)
                    Column(Modifier.weight(1f)) {
                        Text(pc.name, fontWeight = FontWeight.SemiBold, color = RrColors.TextPrimary)
                        Text("${pc.ip}:${pc.port}", fontSize = 12.sp, color = RrColors.TextMuted)
                    }
                    Text("Выбрать", fontSize = 12.sp, color = RrColors.Accent, fontWeight = FontWeight.SemiBold)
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
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text("Подключение по IP и PIN", fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = host,
                        onValueChange = { host = it.trim() },
                        label = { Text("IP-адрес ПК") },
                        placeholder = { Text("192.168.1.50") },
                        singleLine = true,
                        modifier = Modifier.weight(1.7f),
                    )
                    OutlinedTextField(
                        value = portStr,
                        onValueChange = { portStr = it.filter(Char::isDigit).take(5) },
                        label = { Text("Порт") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        modifier = Modifier.weight(1f),
                    )
                }
                OutlinedTextField(
                    value = pin,
                    onValueChange = { pin = it.filter(Char::isDigit).take(6) },
                    label = { Text("6-значный PIN с экрана ПК") },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                    modifier = Modifier.fillMaxWidth(),
                )
                if (errorMsg != null) {
                    Text(errorMsg!!, color = Color(0xFFFCA5A5), fontSize = 12.sp)
                }
                Button(
                    onClick = {
                        val p = portStr.toIntOrNull() ?: 8765
                        if (host.isBlank() || pin.length != 6) {
                            errorMsg = "Введите IP-адрес и 6-значный PIN"
                        } else {
                            tryConnect(PcTarget(name = host, host = host, port = p, pin = pin))
                        }
                    },
                    enabled = !busy,
                    colors = ButtonDefaults.buttonColors(containerColor = RrColors.Primary),
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.fillMaxWidth().height(48.dp),
                ) {
                    if (busy) {
                        CircularProgressIndicator(modifier = Modifier.size(18.dp), color = Color.White, strokeWidth = 2.dp)
                    } else {
                        Text("Подключиться", fontWeight = FontWeight.SemiBold)
                    }
                }
            }
        }

        if (savedHosts.isNotEmpty()) {
            item {
                Text("Сохранённые компьютеры", fontSize = 12.sp, color = RrColors.TextMuted, fontWeight = FontWeight.SemiBold)
            }
            items(savedHosts, key = { it.key }) { item ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(14.dp))
                        .background(RrColors.Card)
                        .border(1.dp, RrColors.Border, RoundedCornerShape(14.dp))
                        .clickable { tryConnect(item) }
                        .padding(horizontal = 14.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(Icons.Default.Computer, contentDescription = null, tint = RrColors.Accent)
                    Spacer(Modifier.size(10.dp))
                    Column(Modifier.weight(1f)) {
                        Text(item.name, fontWeight = FontWeight.SemiBold, color = RrColors.TextPrimary)
                        Text("${item.host}:${item.port}", fontSize = 12.sp, color = RrColors.TextMuted)
                    }
                    IconButton(onClick = { onDeleteHost(item.key) }) {
                        Icon(Icons.Default.Delete, contentDescription = "Удалить", tint = RrColors.TextMuted)
                    }
                }
            }
        }
    }
}
