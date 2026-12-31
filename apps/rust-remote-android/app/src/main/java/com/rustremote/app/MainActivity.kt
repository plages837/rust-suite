package com.rustremote.app

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import com.rustremote.app.ui.ConnectScreen
import com.rustremote.app.ui.DashboardScreen
import com.rustremote.app.ui.RustRemoteTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val store = SavedHostsStore(this)

        setContent {
            RustRemoteTheme {
                var savedHosts by remember { mutableStateOf(store.loadAll()) }
                var activeTarget by remember { mutableStateOf(store.loadLast()) }

                val current = activeTarget
                if (current == null) {
                    ConnectScreen(
                        savedHosts = savedHosts,
                        onConnected = { pc ->
                            store.save(pc)
                            savedHosts = store.loadAll()
                            activeTarget = pc
                        },
                        onDeleteHost = { key ->
                            store.remove(key)
                            savedHosts = store.loadAll()
                        },
                    )
                } else {
                    DashboardScreen(
                        target = current,
                        onDisconnect = {
                            store.clearLast()
                            activeTarget = null
                        },
                    )
                }
            }
        }
    }
}
