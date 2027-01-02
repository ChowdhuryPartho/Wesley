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

    /**
     * The real screen gate, supplied by MainActivity once a
     * `SessionController` exists behind the UniFFI bridge. Until that
     * lands in the build the hook is null and [screenAllowed] falls
     * back to the mirror below; the core stays authoritative the
     * moment the hook is wired.
     */
    fun interface ScreenGate {
        fun allowed(
            foregroundApp: String,
            windowLabel: String?,
            hasPasswordField: Boolean,
            looksLikeOtp: Boolean,
        ): Boolean
    }

    var screenGate: ScreenGate? = null

    /**
     * Should the current screen be captured and sent anywhere? Routes
     * through the Rust privacy gate when one is wired; otherwise the
     * Kotlin mirror answers, always refusing a password field or an
     * OTP screen outright.
     */
    fun screenAllowed(
        foregroundApp: String,
        windowLabel: String? = null,
        hasPasswordField: Boolean = false,
        looksLikeOtp: Boolean = false,
    ): Boolean {
        if (hasPasswordField || looksLikeOtp) return false
        return screenGate?.allowed(foregroundApp, windowLabel, hasPasswordField, looksLikeOtp)
            ?: !isProtectedApp(foregroundApp)
    }
}
