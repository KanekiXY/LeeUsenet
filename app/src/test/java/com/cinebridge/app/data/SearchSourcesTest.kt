package com.cinebridge.app.data

import com.cinebridge.app.SearchResultUtils
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SearchSourcesTest {
    @Test
    fun publicSourcesAreEnabledByDefault() {
        val sources = SearchSources()
        assertTrue(sources.torrentioConfigured)
        assertTrue(sources.eztvConfigured)
        assertTrue(sources.internetArchiveConfigured)
        assertTrue(sources.torrentsCsvConfigured)
        assertTrue(sources.knabenConfigured)
        assertTrue(sources.apibayConfigured)
        assertFalse(sources.prowlarrConfigured)
        assertFalse(sources.jackettConfigured)
        assertEquals(
            listOf(
                "torrentio" to true,
                "eztv" to true,
                "internetarchive" to true,
                "torrents-csv" to true,
                "knaben" to true,
                "apibay" to true,
                "prowlarr" to false,
                "jackett" to false,
            ),
            sources.configuredSourceNames(),
        )
    }

    @Test
    fun parsesTorznabEndpointLines() {
        val sources = SearchSources(
            torznab = """
                Example|https://indexer.example/api|key1
                Broken|notaurl|key2
                no-pipes-here
                Second|https://second.example/torznab|key3;Third|https://third.example/api|key4
            """.trimIndent(),
        )
        val endpoints = sources.torznabEndpoints()
        assertEquals(3, endpoints.size)
        assertEquals("Example", endpoints[0].name)
        assertEquals("https://indexer.example/api", endpoints[0].url)
        assertEquals("key1", endpoints[0].apiKey)
        assertEquals("Second", endpoints[1].name)
        assertEquals("Third", endpoints[2].name)
    }

    @Test
    fun caseInsensitiveCategoryLookup() {
        assertEquals(Category.Movie, Category.fromId("movie"))
        assertEquals(Category.Tv, Category.fromId("tv"))
        assertEquals(Category.Anime, Category.fromId("anime"))
        assertEquals(Category.All, Category.fromId("unknown"))
        assertEquals(Category.All, Category.fromId(null))
    }

    @Test
    fun accountIdentityFallsBackToEmail() {
        val account = Account("torbox", "", "person@example.com", "premium", true, "")
        assertEquals("person@example.com", account.displayIdentity())
    }

    @Test
    fun filtersAndSortsResultsWithoutFabricatingSeeders() {
        val a = SearchResult(
            id = "1",
            title = "Film A",
            source = "torrentio",
            sourceId = "",
            category = "movie",
            sizeBytes = 2_000_000_000,
            seeders = 50,
            leechers = null,
            magnet = "magnet:?xt=urn:btih:01",
            torrentUrl = "",
            infoUrl = "",
            infoHash = "01",
            publishedAt = "2024-01-01T00:00:00Z",
            quality = "1080p",
        )
        val b = SearchResult(
            id = "2",
            title = "Film B",
            source = "knaben",
            sourceId = "",
            category = "movie",
            sizeBytes = 5_000_000_000,
            seeders = 150,
            leechers = 10,
            magnet = "magnet:?xt=urn:btih:02",
            torrentUrl = "",
            infoUrl = "",
            infoHash = "02",
            publishedAt = "2025-02-01T00:00:00Z",
            quality = "2160p",
        )
        val c = SearchResult(
            id = "3",
            title = "Film C",
            source = "internetarchive",
            sourceId = "",
            category = "movie",
            sizeBytes = 1_000_000_000,
            seeders = null,
            leechers = null,
            magnet = "",
            torrentUrl = "https://archive.org/download/c/c_archive.torrent",
            infoUrl = "",
            infoHash = "",
            publishedAt = "2020-01-01T00:00:00Z",
            quality = "720p",
        )

        val bySeeders = SearchResultUtils.filterAndSort(listOf(c, a, b), "", "", SearchSort.Seeders)
        assertEquals(listOf("2", "1", "3"), bySeeders.map { it.id })

        val bySize = SearchResultUtils.filterAndSort(listOf(a, b, c), "", "", SearchSort.Size)
        assertEquals(listOf("2", "1", "3"), bySize.map { it.id })

        val only2160p = SearchResultUtils.filterAndSort(listOf(a, b, c), "", "2160p", SearchSort.Relevance)
        assertEquals(listOf("2"), only2160p.map { it.id })

        val onlyArchive = SearchResultUtils.filterAndSort(listOf(a, b, c), "internetarchive", "", SearchSort.Relevance)
        assertEquals(listOf("3"), onlyArchive.map { it.id })
    }
}
