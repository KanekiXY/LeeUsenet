package com.cinebridge.app.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cinebridge.app.data.SourceStatus
import com.cinebridge.app.data.Format
import com.cinebridge.app.ui.theme.Accent
import com.cinebridge.app.ui.theme.Accent2
import com.cinebridge.app.ui.theme.BgElev2
import com.cinebridge.app.ui.theme.Blue
import com.cinebridge.app.ui.theme.DmSans
import com.cinebridge.app.ui.theme.Green
import com.cinebridge.app.ui.theme.Line
import com.cinebridge.app.ui.theme.LineSoft
import com.cinebridge.app.ui.theme.Purple
import com.cinebridge.app.ui.theme.Red
import com.cinebridge.app.ui.theme.TextDim
import com.cinebridge.app.ui.theme.TextMain
import com.cinebridge.app.ui.theme.TextMuted
import com.cinebridge.app.ui.theme.Yellow

@Composable
fun CinePanel(
    modifier: Modifier = Modifier,
    contentPadding: androidx.compose.foundation.layout.PaddingValues = androidx.compose.foundation.layout.PaddingValues(22.dp),
    content: @Composable androidx.compose.foundation.layout.BoxScope.() -> Unit,
) {
    Box(
        modifier = modifier
            .clip(RoundedCornerShape(20.dp))
            .background(Brush.verticalGradient(listOf(Color(0xF2181D24), Color(0xF213171C))))
            .border(1.dp, Line, RoundedCornerShape(20.dp))
            .padding(contentPadding),
        content = content,
    )
}

@Composable
fun PrimaryButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    loading: Boolean = false,
    icon: ImageVector? = null,
    compact: Boolean = false,
) {
    val active = enabled && !loading
    Row(
        modifier = modifier
            .height(if (compact) 38.dp else 48.dp)
            .clip(RoundedCornerShape(if (compact) 10.dp else 12.dp))
            .background(Brush.verticalGradient(listOf(Accent2, Accent)))
            .alpha(if (active) 1f else 0.55f)
            .clickable(enabled = active, onClick = onClick)
            .padding(horizontal = if (compact) 14.dp else 20.dp),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (loading) {
            CircularProgressIndicator(
                modifier = Modifier.size(16.dp),
                strokeWidth = 2.dp,
                color = Color(0xFF1A140E),
            )
        } else if (icon != null) {
            Icon(icon, contentDescription = null, tint = Color(0xFF1A140E), modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(7.dp))
        }
        Text(
            text = text,
            color = Color(0xFF1A140E),
            fontFamily = DmSans,
            fontWeight = FontWeight.Bold,
            fontSize = if (compact) 12.sp else 14.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
fun SecondaryButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    icon: ImageVector? = null,
    compact: Boolean = false,
    loading: Boolean = false,
) {
    val active = enabled && !loading
    Row(
        modifier = modifier
            .height(if (compact) 38.dp else 46.dp)
            .clip(RoundedCornerShape(if (compact) 10.dp else 12.dp))
            .background(Color.White.copy(alpha = 0.04f))
            .border(1.dp, Line, RoundedCornerShape(if (compact) 10.dp else 12.dp))
            .alpha(if (active) 1f else 0.5f)
            .clickable(enabled = active, onClick = onClick)
            .padding(horizontal = if (compact) 12.dp else 16.dp),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (loading) {
            CircularProgressIndicator(
                modifier = Modifier.size(14.dp),
                strokeWidth = 2.dp,
                color = TextMuted,
            )
            Spacer(Modifier.width(6.dp))
        } else if (icon != null) {
            Icon(icon, contentDescription = null, tint = TextMain, modifier = Modifier.size(16.dp))
            Spacer(Modifier.width(6.dp))
        }
        Text(
            text,
            color = TextMain,
            fontFamily = DmSans,
            fontWeight = FontWeight.Bold,
            fontSize = if (compact) 11.sp else 13.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
fun GhostButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    danger: Boolean = false,
    icon: ImageVector? = null,
    compact: Boolean = false,
) {
    Row(
        modifier = modifier
            .height(if (compact) 38.dp else 46.dp)
            .clip(RoundedCornerShape(if (compact) 10.dp else 12.dp))
            .alpha(if (enabled) 1f else 0.45f)
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = if (compact) 10.dp else 14.dp),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Icon(
                icon,
                contentDescription = null,
                tint = if (danger) Red else TextMuted,
                modifier = Modifier.size(16.dp),
            )
            Spacer(Modifier.width(6.dp))
        }
        Text(
            text,
            color = if (danger) Color(0xFFFFB4AE) else TextMuted,
            fontFamily = DmSans,
            fontWeight = FontWeight.SemiBold,
            fontSize = if (compact) 11.sp else 13.sp,
            maxLines = 1,
        )
    }
}

@Composable
fun Badge(
    text: String,
    color: Color = TextMuted,
    background: Color = Color.White.copy(alpha = 0.05f),
    modifier: Modifier = Modifier,
) {
    Text(
        text = text,
        modifier = modifier
            .clip(CircleShape)
            .background(background)
            .padding(horizontal = 9.dp, vertical = 4.dp),
        color = color,
        fontFamily = DmSans,
        fontWeight = FontWeight.Bold,
        fontSize = 10.5.sp,
        maxLines = 1,
    )
}

@Composable
fun CategoryBadge(category: String) {
    val (color, background) = when (category) {
        "movie" -> Accent2 to Accent.copy(alpha = 0.12f)
        "tv" -> Color(0xFF9CC8FF) to Blue.copy(alpha = 0.12f)
        "anime" -> Purple to Purple.copy(alpha = 0.1f)
        else -> TextMuted to Color.White.copy(alpha = 0.06f)
    }
    Badge(Format.categoryLabel(category), color = color, background = background)
}

@Composable
fun StatusBadge(status: String) {
    val (color, background) = when (status) {
        "queued" -> Yellow to Yellow.copy(alpha = 0.10f)
        "processing" -> Color(0xFF9CC8FF) to Blue.copy(alpha = 0.10f)
        "ready" -> Color(0xFF9DDBB8) to Green.copy(alpha = 0.10f)
        "failed" -> Color(0xFFFFB4AE) to Red.copy(alpha = 0.10f)
        "cancelled" -> Color(0xFFC0C8D2) to Color.White.copy(alpha = 0.05f)
        else -> Color(0xFFC0C8D2) to Color.White.copy(alpha = 0.05f)
    }
    Badge(
        text = Format.statusLabel(status),
        color = color,
        background = background,
        modifier = Modifier.border(1.dp, color.copy(alpha = 0.18f), CircleShape),
    )
}

@Composable
fun StatusDot(ok: Boolean?, modifier: Modifier = Modifier) {
    val color = when (ok) {
        true -> Green
        false -> Red
        null -> TextDim
    }
    Box(
        modifier = modifier
            .size(8.dp)
            .clip(CircleShape)
            .background(color)
            .border(3.dp, color.copy(alpha = 0.12f), CircleShape),
    )
}

@Composable
fun SourceStatusChip(status: SourceStatus) {
    val color = when {
        !status.configured -> TextDim
        status.pending -> Blue
        status.ok -> Green
        status.circuitOpen -> Yellow
        else -> Red
    }
    val label = when {
        !status.configured -> "${status.name}: disabled"
        status.pending -> "${status.name}: searching…"
        status.ok -> "${status.name}: ${status.count} (${status.elapsedMs}ms)"
        status.circuitOpen -> "${status.name}: paused"
        else -> "${status.name}: ${status.error.ifBlank { "failed" }}"
    }
    Row(
        modifier = Modifier
            .clip(CircleShape)
            .background(Color.White.copy(alpha = 0.03f))
            .border(1.dp, color.copy(alpha = 0.25f), CircleShape)
            .padding(horizontal = 10.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(Modifier.size(6.dp).clip(CircleShape).background(color))
        Text(
            Format.truncate(label, 90),
            color = color.copy(alpha = 0.9f),
            fontFamily = DmSans,
            fontSize = 10.5.sp,
            fontWeight = FontWeight.SemiBold,
        )
    }
}

@Composable
fun EmptyState(
    icon: ImageVector,
    title: String,
    text: String,
    modifier: Modifier = Modifier,
    actions: @Composable () -> Unit = {},
) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(Color.Black.copy(alpha = 0.12f))
            .border(1.dp, Color(0xFF2E3843), RoundedCornerShape(16.dp))
            .padding(horizontal = 24.dp, vertical = 38.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            modifier = Modifier
                .size(64.dp)
                .clip(RoundedCornerShape(18.dp))
                .background(Accent.copy(alpha = 0.08f)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(icon, contentDescription = null, tint = Accent, modifier = Modifier.size(30.dp))
        }
        Spacer(Modifier.height(14.dp))
        Text(
            title,
            color = TextMain,
            fontFamily = DmSans,
            fontWeight = FontWeight.Bold,
            fontSize = 17.sp,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(6.dp))
        Text(
            text,
            color = TextMuted,
            fontFamily = DmSans,
            fontSize = 13.sp,
            lineHeight = 21.sp,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(16.dp))
        actions()
    }
}

@Composable
fun FieldLabel(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        modifier = modifier,
        color = TextMuted,
        fontFamily = DmSans,
        fontWeight = FontWeight.SemiBold,
        fontSize = 12.sp,
    )
}

@Composable
fun CineTextField(
    value: String,
    onValueChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    placeholder: String = "",
    singleLine: Boolean = true,
    trailingIcon: @Composable (() -> Unit)? = null,
    leadingIcon: @Composable (() -> Unit)? = null,
    visualTransformation: VisualTransformation = VisualTransformation.None,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
    keyboardActions: KeyboardActions = KeyboardActions.Default,
    minLines: Int = 1,
) {
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        modifier = modifier,
        placeholder = {
            if (placeholder.isNotBlank()) {
                Text(placeholder, color = Color(0xFF6F7B88), fontFamily = DmSans, fontSize = 13.sp)
            }
        },
        singleLine = singleLine,
        minLines = minLines,
        textStyle = LocalTextStyle.current.copy(
            fontFamily = DmSans,
            fontSize = 14.sp,
            color = TextMain,
        ),
        shape = RoundedCornerShape(10.dp),
        colors = OutlinedTextFieldDefaults.colors(
            focusedBorderColor = Accent.copy(alpha = 0.7f),
            unfocusedBorderColor = Color(0xFF34404D),
            focusedContainerColor = Color(0xFF0F1318),
            unfocusedContainerColor = Color(0xFF0F1318),
            cursorColor = Accent,
            focusedTextColor = TextMain,
            unfocusedTextColor = TextMain,
            focusedPlaceholderColor = Color(0xFF6F7B88),
            unfocusedPlaceholderColor = Color(0xFF6F7B88),
        ),
        trailingIcon = trailingIcon,
        leadingIcon = leadingIcon,
        visualTransformation = visualTransformation,
        keyboardOptions = keyboardOptions,
        keyboardActions = keyboardActions,
    )
}

@Composable
fun SecurityNote(title: String, body: String, modifier: Modifier = Modifier) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(Accent.copy(alpha = 0.07f))
            .border(1.dp, Accent.copy(alpha = 0.18f), RoundedCornerShape(14.dp))
            .padding(16.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(
            modifier = Modifier
                .size(26.dp)
                .clip(RoundedCornerShape(8.dp))
                .background(Accent.copy(alpha = 0.16f)),
            contentAlignment = Alignment.Center,
        ) {
            Text("!", color = Accent, fontWeight = FontWeight.ExtraBold, fontSize = 14.sp)
        }
        Column {
            Text(
                title,
                color = Color(0xFFF0D7B0),
                fontFamily = DmSans,
                fontWeight = FontWeight.Bold,
                fontSize = 13.sp,
            )
            Spacer(Modifier.height(3.dp))
            Text(
                body,
                color = Color(0xFFD8CCB9),
                fontFamily = DmSans,
                fontSize = 12.5.sp,
                lineHeight = 20.sp,
            )
        }
    }
}

@Composable
fun SectionHeading(title: String, subtitle: String? = null, modifier: Modifier = Modifier) {
    Column(modifier) {
        Text(title, style = MaterialTheme.typography.titleLarge, color = TextMain)
        if (!subtitle.isNullOrBlank()) {
            Spacer(Modifier.height(4.dp))
            Text(subtitle, color = TextMuted, style = MaterialTheme.typography.bodySmall, lineHeight = 19.sp)
        }
    }
}

@Composable
fun InlineMessage(message: String, ok: Boolean, modifier: Modifier = Modifier) {
    if (message.isBlank()) return
    Text(
        message,
        modifier = modifier,
        color = if (ok) Color(0xFF9DDBB8) else Color(0xFFFFB4AE),
        fontFamily = DmSans,
        fontSize = 12.sp,
        lineHeight = 18.sp,
    )
}

@Composable
fun KeyBadge(saved: Boolean) {
    Badge(
        text = if (saved) "Key saved" else "Not configured",
        color = if (saved) Color(0xFF9DDBB8) else TextDim,
        background = if (saved) Green.copy(alpha = 0.1f) else Color.White.copy(alpha = 0.05f),
        modifier = Modifier.border(
            1.dp,
            if (saved) Green.copy(alpha = 0.2f) else LineSoft,
            CircleShape,
        ),
    )
}

@Composable
fun SectionSpacer(height: Int = 18) = Spacer(Modifier.height(height.dp))

@Composable
fun MetaItem(label: String, value: String, color: Color = TextDim) {
    Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(label, color = TextMuted, fontFamily = DmSans, fontWeight = FontWeight.SemiBold, fontSize = 11.sp)
        Text(value, color = color, fontFamily = DmSans, fontSize = 11.sp, maxLines = 1)
    }
}

@Composable
fun PillRail(content: @Composable () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        content()
    }
}
