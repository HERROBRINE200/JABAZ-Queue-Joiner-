package com.jabaz.queuejoiner.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.jabaz.queuejoiner.shared.models.ActivityCategory
import com.jabaz.queuejoiner.shared.models.ActivityLogEntry
import com.jabaz.queuejoiner.ui.components.GlassCard
import com.jabaz.queuejoiner.ui.components.StatusBadge
import com.jabaz.queuejoiner.ui.theme.JabazColors
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

@Composable
fun ActivityHistoryScreen(
    logs: List<ActivityLogEntry>,
    onClearLogs: () -> Unit
) {
    var selectedCategory by remember { mutableStateOf<ActivityCategory?>(null) }
    val filtered = remember(logs, selectedCategory) {
        if (selectedCategory == null) logs else logs.filter { it.category == selectedCategory }
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        item {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Text("Sanitized Logs (${filtered.size})", style = MaterialTheme.typography.titleMedium)
                OutlinedButton(onClick = onClearLogs) {
                    Text("Clear")
                }
            }
        }

        item {
            LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                item {
                    FilterChip(
                        selected = selectedCategory == null,
                        onClick = { selectedCategory = null },
                        label = { Text("All") }
                    )
                }
                items(ActivityCategory.entries) { cat ->
                    FilterChip(
                        selected = selectedCategory == cat,
                        onClick = { selectedCategory = cat },
                        label = { Text(cat.name.lowercase().replaceFirstChar { it.uppercase() }) }
                    )
                }
            }
        }

        if (filtered.isEmpty()) {
            item {
                GlassCard {
                    Text("No activity logs recorded.", color = JabazColors.TextMuted)
                }
            }
        } else {
            items(filtered, key = { it.id }) { entry ->
                GlassCard {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween
                    ) {
                        StatusBadge(entry.category.name, JabazColors.SoftPurple)
                        Text(
                            SimpleDateFormat("HH:mm:ss", Locale.getDefault()).format(Date(entry.timestampEpochMs)),
                            style = MaterialTheme.typography.labelMedium,
                            color = JabazColors.TextMuted
                        )
                    }
                    Text(entry.title, color = JabazColors.TextPrimary)
                    Text(entry.detail, style = MaterialTheme.typography.bodySmall, color = JabazColors.TextSecondary)
                }
            }
        }
    }
}
