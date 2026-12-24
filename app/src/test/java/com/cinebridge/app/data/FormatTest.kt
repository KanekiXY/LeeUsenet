package com.cinebridge.app.data

import org.junit.Assert.assertEquals
import org.junit.Test

class FormatTest {
    @Test
    fun formatsByteSizes() {
        assertEquals("—", Format.bytes(0))
        assertEquals("512 B", Format.bytes(512))
        assertEquals("1.00 KB", Format.bytes(1024))
        assertEquals("4.20 GB", Format.bytes(4_509_715_660))
    }

    @Test
    fun labelsStatusesAndCategories() {
        assertEquals("Queued", Format.statusLabel("queued"))
        assertEquals("Processing", Format.statusLabel("processing"))
        assertEquals("Ready", Format.statusLabel("ready"))
        assertEquals("Unknown", Format.statusLabel("other"))
        assertEquals("Movie", Format.categoryLabel("movie"))
        assertEquals("TV", Format.categoryLabel("tv"))
        assertEquals("Anime", Format.categoryLabel("anime"))
    }

    @Test
    fun truncatesLongText() {
        assertEquals("short", Format.truncate("short", 10))
        assertEquals("abcde…", Format.truncate("abcdefgh", 6))
    }

    @Test
    fun pluralizes() {
        assertEquals("1 result", Format.plural(1, "result"))
        assertEquals("3 results", Format.plural(3, "result"))
    }
}
