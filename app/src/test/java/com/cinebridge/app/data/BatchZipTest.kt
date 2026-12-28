package com.cinebridge.app.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class BatchZipTest {
    @Test
    fun clampsBatchLimit() {
        assertEquals(20, BatchZip.maxItems())
        assertEquals(20, BatchZip.maxItems(0))
        assertEquals(20, BatchZip.maxItems(-5))
        assertEquals(8, BatchZip.maxItems(8))
        assertEquals(100, BatchZip.maxItems(500))
    }

    @Test
    fun detectsHttpUrls() {
        assertTrue(BatchZip.isHttpUrl("https://example.com/file.mkv"))
        assertTrue(BatchZip.isHttpUrl("HTTP://example.com/file.mkv"))
        assertFalse(BatchZip.isHttpUrl("ftp://example.com/file.mkv"))
        assertFalse(BatchZip.isHttpUrl(""))
    }

    @Test
    fun sanitizesZipBaseNames() {
        assertEquals("Show.Name.S01E01", BatchZip.sanitizeZipBase("Show.Name.S01E01.mkv"))
        assertEquals("Show.Name.1080p", BatchZip.sanitizeZipBase("Show Name (1080p)! .MKV"))
        assertEquals("", BatchZip.sanitizeZipBase("..."))
    }

    @Test
    fun parsesEpisodeInfo() {
        assertEquals(EpisodeInfo(1, 1), BatchZip.parseEpisodeInfo("Show.Name.S01E01.mkv"))
        assertEquals(EpisodeInfo(2, 4), BatchZip.parseEpisodeInfo("Show 2x04.mkv"))
        assertEquals(EpisodeInfo(0, 5), BatchZip.parseEpisodeInfo("Show Episode 5.mkv"))
        assertEquals(EpisodeInfo(0, 5), BatchZip.parseEpisodeInfo("Show.E05.mkv"))
        assertEquals(EpisodeInfo(0, 0), BatchZip.parseEpisodeInfo("cold.open.mkv"))
    }

    @Test
    fun derivesSeasonBase() {
        assertEquals(SeasonBase("Show.Name", 1), BatchZip.deriveSeasonBase("Show.Name.S01.1080p"))
        assertEquals(SeasonBase("Show.Name", 2), BatchZip.deriveSeasonBase("Show Name Season 2 Pack"))
        assertEquals(SeasonBase("Show.Name.S01E01", 0), BatchZip.deriveSeasonBase("Show.Name.S01E01.mkv"))
        assertEquals(SeasonBase("Season", 0), BatchZip.deriveSeasonBase(""))
    }

    @Test
    fun buildsSmartZipFilenames() {
        val links = listOf(
            "Show.Name.S01E01.1080p.mkv",
            "Show.Name.S01E02.1080p.mkv",
            "Show.Name.S01E03.1080p.mkv",
        )
        assertEquals(
            "Show.Name.S01.E01-E03.zip",
            BatchZip.buildZipFilename("Show.Name.S01.1080p", links, listOf(0, 1, 2), isAll = false),
        )
        assertEquals(
            "Show.Name.S01.E01.zip",
            BatchZip.buildZipFilename("Show.Name.S01.1080p", links, listOf(0), isAll = false),
        )
        assertEquals(
            "Show.Name.S01.ALL.zip",
            BatchZip.buildZipFilename("Show.Name.S01.1080p", links, listOf(0, 1, 2), isAll = true),
        )
        assertEquals(
            "Show.Name.S01.E01,E03.zip",
            BatchZip.buildZipFilename("Show.Name.S01.1080p", links, listOf(0, 2), isAll = false),
        )
    }

    @Test
    fun fallsBackWhenEpisodeInfoIsMissingOrDuplicated() {
        assertEquals(
            "Some.Show.2EP.zip",
            BatchZip.buildZipFilename("Some Show", listOf("cold.open.mkv", "second.mkv"), listOf(0, 1), isAll = false),
        )
        assertEquals(
            "Show.Name.S01.2EP.zip",
            BatchZip.buildZipFilename(
                "Show.Name.S01.1080p",
                listOf("Show.Name.S01E01.mkv", "Show.Name.S01E01.REPACK.mkv"),
                listOf(0, 1),
                isAll = false,
            ),
        )
    }

    @Test
    fun derivesSeasonFromLinkNamesWhenTitleHasNone() {
        assertEquals(
            "Show.Name.Pack.S02.E01-E02.zip",
            BatchZip.buildZipFilename(
                "Show.Name.Pack",
                listOf("Show.Name.S02E01.mkv", "Show.Name.S02E02.mkv"),
                listOf(0, 1),
                isAll = false,
            ),
        )
        assertEquals(
            "Show.Name.S02.ALL.zip",
            BatchZip.buildZipFilename("Show Name Season 2 Pack", listOf("a.mkv", "b.mkv"), listOf(0, 1), isAll = true),
        )
    }

    @Test
    fun listsUpToEightNonContiguousEpisodes() {
        val names = (1..9).map { "Show.S01E%02d.mkv".format(it * 2) }
        assertEquals(
            "Show.S01.9EP.zip",
            BatchZip.buildZipFilename("Show.S01", names, names.indices.toList(), isAll = false),
        )
        val few = listOf("Show.S01E01.mkv", "Show.S01E03.mkv", "Show.S01E07.mkv")
        assertEquals(
            "Show.S01.E01,E03,E07.zip",
            BatchZip.buildZipFilename("Show.S01", few, few.indices.toList(), isAll = false),
        )
    }
}
