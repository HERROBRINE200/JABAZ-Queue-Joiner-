package com.jabaz.queuejoiner.ui.screens

import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.scale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.jabaz.queuejoiner.ui.components.JabazBackdrop
import com.jabaz.queuejoiner.ui.components.JabazEmblem
import com.jabaz.queuejoiner.ui.theme.JabazColors
import kotlinx.coroutines.delay

@Composable
fun SplashScreen(
    isAuthenticated: Boolean,
    onFinished: (Boolean) -> Unit
) {
    val transition = rememberInfiniteTransition(label = "jabaz_pulse")
    val scale by transition.animateFloat(
        initialValue = 0.96f,
        targetValue = 1.04f,
        animationSpec = infiniteRepeatable(tween(900), RepeatMode.Reverse),
        label = "scale"
    )

    LaunchedEffect(Unit) {
        delay(900)
        onFinished(isAuthenticated)
    }

    JabazBackdrop(modifier = Modifier.fillMaxSize()) {
        Column(
            modifier = Modifier.fillMaxSize(),
            verticalArrangement = Arrangement.Center,
            horizontalAlignment = Alignment.CenterHorizontally
        ) {
            JabazEmblem(size = 96.dp)
            Spacer(modifier = Modifier.height(20.dp))
            Text(
                text = "JABAZ",
                style = MaterialTheme.typography.headlineMedium,
                fontSize = 30.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = 5.sp,
                color = JabazColors.TextPrimary,
                modifier = Modifier.scale(scale)
            )
            Text(
                text = "QUEUE JOINER",
                style = MaterialTheme.typography.labelMedium,
                color = JabazColors.ElectricCyan,
                letterSpacing = 3.sp
            )
            Spacer(modifier = Modifier.height(28.dp))
            LinearProgressIndicator(
                color = JabazColors.ElectricCyan,
                trackColor = JabazColors.DeepViolet
            )
        }
    }
}
