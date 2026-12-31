package ai.wesley.app

/**
 * Single seam between the Android shell and the Rust core. The Kotlin
 * side never talks to model providers directly and the Rust side never
 * touches Android APIs: everything crosses here.
 *
 * `uniffi.wesley_core` is generated from the Rust core by UniFFI
 * (see README, "Generating the bridge"). Until that class lands in the
 * build, the stub below keeps the app installable with behavior rules
 * (dry-run, privacy) enforced in Kotlin as a mirror of the core's.
 */
object CoreBridge {
    var dryRun: Boolean = true
        private set

    /** Mirror of the core's protected list; the core stays authoritative. */
    private val protectedTokens = listOf(
        "bkash", "nagad", "rocket", "upay", "cellfin", "astha", "citytouch",
        "brac", "dutchbang", "dbbl", "password", "authenticator", "otp",
    )

    val isProtectedApp: (String) -> Boolean = { pkg ->
        val p = pkg.lowercase()
        protectedTokens.any { p.contains(it) }
    }

    fun setDryRun(on: Boolean) {
        dryRun = on
    }
}
