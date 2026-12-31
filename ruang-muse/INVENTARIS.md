# Peta fitur MultiMuseAI Windows 1.4.0 → Ruang Muse 0.6.0

## Bukti dan batas audit

REA 7.2.0 menganalisis app.asar yang terpasang dengan mode struktur. Hasilnya 110 berkas relevan, 96 JavaScript diparsing, nol kegagalan parsing, 724 temuan, 1.388 simpul dan 1.580 relasi. Grafik REA berstatus parsial. REA mendeteksi 124 handler proses utama dan 124 transmisi renderer, tetapi tidak membuktikan pasangan secara otomatis. Nama dan nomor baris di bawah diperiksa secara terpisah dari main.js. Enam berkas utama juga dianalisis secara semantik.

Paket yang diperiksa memiliki SHA-256 544a8ad6da34d39ef1689e5227b8a1452fb512441f64be018edc806dacfd9db9. Perintah dari direktori REA:

    node node_modules/rea-agents/scripts/rea.mjs analyze-javascript-application D:/MultiMuseAI/resources/app.asar --semantic-analysis structure-only --detail summary --evidence_output muse-inventory.json --no-retain --token-limit 450

Ini audit statis paket Windows, bukan verifikasi server Meta, lisensi atau semua perilaku runtime. Ekstensi eksternal, pustaka native dan aplikasi Android berbeda dari cakupan ini. Ringkasan paket dan hasil pengujian terdahulu ada di [AUDIT.md](AUDIT.md).

## Perbandingan 31 kelompok perintah

| Kelompok | Fungsi asli | Ruang Muse 0.6.0 |
|---|---|---|
| state | Status global | Status lokal |
| acc | Slot, avatar, profil, kuota | Lima profil dalam satu jendela, label dan pemeriksaan chat |
| nav | Navigasi | Navigasi panel |
| ui | Panel dan sidebar | Panel baru |
| settings | Preferensi dan folder unduhan | Belum tersedia |
| downloads | Daftar unduhan | Belum tersedia |
| broadcast | Pengiriman ke beberapa akun | Kirim berurutan, jeda, pembatalan |
| room | Ruang percakapan | Ruang HQ, pesan, tugas dan wakil |
| talk | Chat, jajak pendapat, tugas AI | Percakapan, estafet dan jajak pendapat manual |
| handoff | Serah terima proyek dengan lampiran | Estafet teks saja |
| skill | Katalog, transfer, impor GitHub | Impor TXT/MD, katalog, preset. Belum ada impor GitHub |
| stock | Stok media | Stok teks dan empat status. Belum ada lampiran media |
| publish | Publikasi sosial | Draf caption dan tagar. Publikasi manual |
| approval | Izin otomatis | Persetujuan manual untuk kirim dari MCP. Belum ada otomatisasi izin situs |
| stats | Statistik | Hitungan per akun dari 12 pekerjaan |
| net | VPN dan pemeriksaan IP | Deteksi adaptor VPN. Belum ada pemeriksaan IP keluar |
| vps | Profil SSH dan proxy | HTTP dan SOCKS5 per akun tanpa autentikasi. Belum ada SSH |
| monitor | Kuota dan status | Input manual dan pembacaan panel terbuka |
| backup | Cadangan dan pemulihan | Cadangan DPAPI lokal, termasuk papan HQ selain chat |
| sessions | RAM, sesi, cookie | Profil persisten, status terbuka |
| license | Lisensi aplikasi asli | Tidak digunakan |
| tg | Bot Telegram dan media | Satu bot privat, perintah dan hasil |
| update | Pembaruan | Belum tersedia |
| preset | Preset | Tambah, pakai, hapus |
| queue | Antrean | Rotasi, urutan kuota, jeda, berhenti |
| trend | Riset tren | Google Trends Indonesia, filter dan topik diskusi |
| video | Studio video dan FFmpeg | Video lokal WebM. Ekspor belum teruji |
| chromeBridge | Jembatan ekstensi browser | Belum tersedia |
| space | Tautan Space | Simpan, buka pada satu slot, hapus |
| hq | Papan kerja dan konfigurasi kantor | Peta isometrik, tugas dan diskusi langsung. Belum ada 3D atau sinkronisasi Muse Network |
| mcp | Server dan tunnel MCP | 10 tool lokal, tanpa tunnel publik |

## Batas paket dan catatan keamanan

Versi gratis membatasi tiga akun, tiga Space dan dua tujuan Broadcast dengan tempel teks. Pengiriman otomatis, antrean rotasi, persetujuan otomatis, kontrol Telegram, HQ, MCP, proxy, backup dan sebagian monitor memerlukan PRO. Tanda **PRO** di bawah berarti blok handler memuat pemeriksaan isPro atau proRequired. Tanda ini bisa berlaku untuk sebagian parameter saja. Ketiadaan tanda tidak membuktikan akses gratis, karena pengecekan bisa terjadi di tahap lain.

Ruang Muse dibuat secara mandiri. Tidak ada pembacaan atau perubahan lisensi aplikasi asli. Identitas akun perlu diperiksa pengguna. Perintah bot terbatas pada chat pribadi dengan ID pengguna yang dikonfigurasi. Jangan aktifkan persetujuan otomatis atau mengirim rahasia melalui chat. Cadangan Ruang Muse menggunakan DPAPI dan tidak memuat sesi, token bot atau riwayat.

## Sepuluh tool MCP dari paket asli

- `list_accounts` — daftar akun
- `ask_account` — bertanya pada akun
- `relay_between_accounts` — meneruskan jawaban lintas akun
- `hq_read_chat` — membaca chat HQ
- `hq_post_chat` — menulis pesan HQ
- `hq_list_tasks` — melihat tugas
- `hq_add_task` — menambah tugas
- `stock_list` — melihat stok
- `stock_add` — menambah stok
- `skills_list` — melihat katalog skill

## 124 handler IPC

Nomor baris mengacu pada main.js versi 1.4.0. Nama metode berikut adalah inventaris antarmuka, bukan izin eksekusi.

### state

- `state:get` (L3024)

### acc

- `acc:add` (L3044) **PRO**
- `acc:update` (L3058) **PRO**
- `acc:sortByQuota` (L3077)
- `acc:pickAvatar` (L3083)
- `acc:scrapeAvatar` (L3097)
- `acc:activate` (L3115)
- `acc:close` (L3119)
- `acc:openAll` (L3123)
- `acc:menu` (L3133)

### nav

- `nav` (L3182)

### ui

- `ui:overlay` (L3194)
- `ui:sidebar` (L3199)

### settings

- `settings:pickDownloadDir` (L3204)
- `settings:save` (L3213) **PRO**

### downloads

- `downloads:show` (L3223)
- `downloads:clear` (L3227)

### broadcast

- `broadcast:start` (L3232)
- `broadcast:cancel` (L3233)

### room

- `room:add` (L3236) **PRO**
- `room:update` (L3243) **PRO**
- `room:remove` (L3250) **PRO**

### talk

- `talk:send` (L3257) **PRO**
- `talk:createPoll` (L3285) **PRO**
- `talk:votePoll` (L3315)
- `talk:closePoll` (L3321)
- `talk:delete` (L3327)
- `talk:pushToAccount` (L3332)
- `talk:askAccounts` (L3361) **PRO**

### handoff

- `handoff:pickFiles` (L3379) **PRO**
- `handoff:run` (L3398) **PRO**

### skill

- `skill:pickFile` (L3600)
- `skill:transfer` (L3625) **PRO**
- `skill:download` (L3686)
- `skill:read` (L3729)
- `skill:remove` (L3744)
- `skill:inspectGithub` (L3752) **PRO**
- `skill:importGithub` (L3757) **PRO**

### stock

- `stock:add` (L3833) **PRO**
- `stock:update` (L3840) **PRO**
- `stock:remove` (L3847) **PRO**
- `stock:pickMedia` (L3853) **PRO**
- `stock:importDownloads` (L3875) **PRO**

### publish

- `publish:setState` (L3903) **PRO**
- `publish:nav` (L3931) **PRO**
- `publish:autofill` (L3948) **PRO**
- `publish:attachFile` (L3966) **PRO**
- `publish:markPublished` (L4029) **PRO**
- `publish:generateMeta` (L4045)

### approval

- `approval:setAccount` (L4048) **PRO**
- `approval:scanNow` (L4055) **PRO**
- `approval:clearLogs` (L4069)

### stats

- `stats:clear` (L4075)

### net

- `net:vpnStatus` (L4081)
- `net:checkIp` (L4090)
- `net:checkAllIps` (L4103) **PRO**

### vps

- `vps:pickKey` (L4158) **PRO**
- `vps:add` (L4173) **PRO**
- `vps:update` (L4193) **PRO**
- `vps:remove` (L4218) **PRO**
- `vps:connect` (L4226) **PRO**
- `vps:disconnect` (L4231) **PRO**
- `vps:applyGlobal` (L4238) **PRO**
- `vps:applyAccount` (L4253) **PRO**

### monitor

- `monitor:refreshOne` (L4272)
- `monitor:refreshAll` (L4286) **PRO**
- `monitor:updateQuota` (L4303) **PRO**

### backup

- `backup:export` (L4330) **PRO**
- `backup:import` (L4355) **PRO**

### sessions

- `sessions:info` (L4399)
- `sessions:setKeepAlive` (L4451) **PRO**
- `sessions:sleepNonKeepAlive` (L4461)
- `sessions:clearCookies` (L4470)

### license

- `license:status` (L4476)
- `license:activate` (L4478)
- `license:verify` (L4487)
- `license:deactivate` (L4496)
- `license:openWhatsapp` (L4505)

### tg

- `tg:saveConfig` (L4529) **PRO**
- `tg:setAccountBot` (L4565) **PRO**
- `tg:detectGroups` (L4591) **PRO**
- `tg:start` (L4598) **PRO**
- `tg:stop` (L4616) **PRO**
- `tg:testMessage` (L4624) **PRO**
- `tg:clearLogs` (L4640) **PRO**
- `tg:sendFile` (L4647) **PRO**

### update

- `update:check` (L4653)
- `update:open` (L5118)

### preset

- `preset:add` (L4658) **PRO**
- `preset:update` (L4667)
- `preset:remove` (L4673)

### queue

- `queue:add` (L4680) **PRO**
- `queue:remove` (L4694) **PRO**
- `queue:clearDone` (L4701) **PRO**
- `queue:resetFailed` (L4708) **PRO**
- `queue:clearAll` (L4715) **PRO**
- `queue:stop` (L4723)
- `queue:start` (L4728) **PRO**

### trend

- `trend:search` (L4873) **PRO**
- `trend:buildPrompt` (L4887)
- `trend:openUrl` (L4895)

### video

- `video:status` (L4963)
- `video:pickFfmpeg` (L4967)
- `video:pickFiles` (L4982)
- `video:cancel` (L4997)
- `video:merge` (L5006) **PRO**
- `video:edit` (L5055) **PRO**

### chromeBridge

- `chromeBridge:toggle` (L5129)
- `chromeBridge:rotateToken` (L5140)
- `chromeBridge:openExtFolder` (L5147)

### space

- `space:add` (L5157) **PRO**
- `space:update` (L5172)
- `space:remove` (L5179)
- `space:open` (L5185) **PRO**

### hq

- `hq:updateConfig` (L5235)
- `hq:addTask` (L5241)
- `hq:updateTask` (L5248)
- `hq:removeTask` (L5255)

### mcp

- `mcp:toggle` (L5262) **PRO**
- `mcp:rotateToken` (L5277) **PRO**
- `mcp:clearLogs` (L5286) **PRO**
- `mcp:downloadCloudflared` (L5293) **PRO**
- `mcp:tunnelStart` (L5301) **PRO**
- `mcp:tunnelStop` (L5317)

## Indeks kode aplikasi

Nama fungsi dan kelas yang dideklarasikan secara eksplisit di 30 berkas JavaScript milik aplikasi. Metode objek, fungsi anonim, dependensi dan aset tidak termasuk dalam indeks nama ini.

- `lib/autoApprove.js` — `checkHardFence`, `buildAutoApproveScript`, `visible`, `isButtonDisabled`, `isButtonSelected`, `normText`, `getContextText`, `classifyCategory`, `evaluateAndClick`, `isOptionEl`
- `lib/backup.js` — `sanitizeFilename`, `buildBackupPayload`, `restoreSkillFile`, `applyBackupPayload`
- `lib/broadcast.js` — `buildBroadcastScript`, `sleep`, `visible`, `isLogin`, `findComposer`, `readText`, `setText`, `isAccentedButton`, `clickElement`, `findSend`
- `lib/chromeBridge.js` — `constantTimeEquals`, `generateBridgeToken`, `ChromeBridgeServer`
- `lib/license.js` — `getMachineDomain`, `verifySignedProof`, `maskKey`, `LicenseManager`
- `lib/licenseConfig.js` — konfigurasi atau deklarasi objek
- `lib/mcpServer.js` — `constantTimeEquals`, `generateMcpToken`, `MultiMuseMcpServer`
- `lib/mcpTunnel.js` — `McpTunnelManager`
- `lib/monitor.js` — `parseUsageFromText`, `buildMonitorProbeScript`, `visible`, `cleanLine`, `parseMuseNetworkActivity`, `buildDeepUsageProbeStepScript`, `bodyText`, `vis`, `panels`, `wordIn`, `usageCandidate`, `targetCoords`, `isRecentlyTried`, `isForbiddenLink`, `findMenuRow`, `buildDismissUsageDialogScript`, `buildAvatarScrapeScript`, `isCircular`, `snapshotElement`, `scoreElement`
- `lib/networkCheck.js` — `detectVpnStatus`, `fetchJsonWithTimeout`, `checkSessionIp`
- `lib/promptQueue.js` — `composePresetText`, `isQuotaErrorText`, `pickNextAccount`, `splitBulkPrompts`
- `lib/skillImporter.js` — `httpsGetText`, `encodeRepoPath`, `parseGithubUrl`, `parseSkillFrontmatter`, `buildItemName`, `selectSkillCandidates`, `fetchGithubSkillFile`, `inspectGithubSkills`
- `lib/socialPublish.js` — `getSocialPlatform`, `buildMetadataPrompt`, `buildSocialAutofillScript`, `isVisible`, `queryAllDeep`, `findFirstVisible`, `setNativeInputValue`, `fillField`, `buildAutoMetadataPrompt`, `escapeRegExp`, `isPlaceholderMeta`, `stripMetaDecorators`, `normalizeTags`, `normalizeHashtags`, `parseLabeledFields`, `parseMuseMetadataReply`
- `lib/sshProxy.js` — `parseSocks5Request`, `SshProxyManager`
- `lib/store.js` — `newId`, `defaultAutoApprove`, `defaultUsage`, `normalizeContentItem`, `defaultTelegram`, `normalizeSiteUrl`, `defaultHqConfig`, `defaultRooms`, `Store`
- `lib/talkBridge.js` — `sanitizeReqId`, `escapeRegExp`, `buildTalkBridgePrompt`, `buildMuseChatReadProbeScript`, `visible`, `buildClickRetryButtonScript`, `visible`, `buildMuseReadyProbeScript`, `visible`, `isTalkPlaceholder`, `cleanTalkReplyText`, `extractClosedReply`, `parseTalkBridgeReply`, `buildHandoffExtractPrompt`, `buildHandoffReceivePrompt`
- `lib/telegramBridge.js` — `getMimeType`, `detectTelegramMediaMethod`, `buildMultipartFormData`, `telegramApiMultipart`, `escapeRegExp`, `telegramApiCall`, `splitTelegramText`, `parseMentionedAccounts`, `findAccountByToken`, `parseTelegramCommand`, `TelegramBridge`
- `lib/trendResearch.js` — `httpsGet`, `escapeRegExp`, `splitKeywords`, `decodeXmlEntities`, `extractTag`, `parseGoogleTrendsRss`, `parseGoogleNewsRss`, `phraseMatchesText`, `fetchGoogleTrends`, `fetchGoogleNews`, `fetchYouTubeSuggestions`, `fetchHackerNewsTrends`, `fetchRedditTrends`, `interleaveLists`, `researchViralTopics`, `buildTrendPrompt`
- `lib/updater.js` — `parseVersionParts`, `compareVersions`, `parseDriveFolderHtml`, `fetchHttpsText`, `checkDriveUpdate`
- `lib/videoStudio.js` — `even`, `parseTimeSec`, `testFfmpegCandidate`, `collectWingetFfmpegCandidates`, `findFfmpegBinary`, `probeVideoStream`, `getAspectTarget`, `buildScaleFilter`, `buildMergeArgs`, `buildEditArgs`, `runFfmpeg`
- `renderer/app.js` — `applyTheme`, `getSiteBadgeLabel`, `getPlatformKey`, `toggleSidebar`, `isPro`, `escHtml`, `isSafeAvatarUrl`, `buildMuseMochiSvg`, `renderAvatarHtml`, `syncOverlay`, `openModal`, `closeModals`, `switchPanel`, `openPushModal`, `renderLicenseUI`, `openLicenseModal`, `openBroadcastWithText`, `openPublishWithStock`, `renderSwatches`, `renderAccountAvatarPreview`, `openAccountModal`, `renderSidebarBadges`, `renderPlatformFilterChips`, `renderAccounts`, `renderTopbar`, `renderBroadcastList`, `formatBytes`, `renderDownloads`, `renderUpdateUI`, `showBackupFeedback`, `syncProOrderSummary`, `renderChromeBridgeUI`
- `renderer/guide.js` — `escHtml`, `stripTags`, `chapterMatches`, `ensureShell`, `runShortcut`, `renderContent`, `render`
- `renderer/hq3d.js` — `rgbToHsl`, `rr`, `makeCanvasTex`, `angLerp`, `rot`, `Batch`, `computeLayout`, `drawStylizedFace`, `analyzeAvatarImage`, `HQ3DEngine`
- `renderer/i18n.js` — `setLang`, `getLang`, `t`, `applyStatic`
- `renderer/mcpHub.js` — `escHtml`, `formatTime`, `copyWithFeedback`, `ensureShell`, `renderProLock`, `render`
- `renderer/spaces.js` — `detectPlatformFromUrl`, `platformDisplay`, `formatRelTime`, `render`
- `renderer/studio.js` — `formatPresetLocal`, `showBox`, `ensureShell`, `renderPresetsPane`, `renderPresetCards`, `renderQueuePane`, `renderTrendsPane`, `renderTrendCards`, `render`
- `renderer/workspace.js` — `escHtml`, `formatTime`, `formatBytes`, `highlightMentions`, `getSelectedSender`, `renderProLock`, `ensureTalkShell`, `populateHqApiMuseAccounts`, `applyHqLayoutFlags`, `renderHqInspectHud`, `renderHqTaskBoard`, `renderHqStage`, `updateMentionPopup`, `renderMentionPopupItems`, `insertMention`, `showTalkStatus`, `sendTalkMessage`, `renderTalk`, `renderTalkFeed`, `ensureStockShell`, `renderStock`, `renderStockCards`, `ensureSkillsShell`, `renderSkills`, `renderSkillsGrid`, `renderApproval`, `renderStats`, `refreshVpnStatus`, `checkSingleIp`, `checkAllIpsNow`, `renderNetwork`, `updateVpsAuthFields`, `updateVpsKeyUi`, `openVpsModal`, `openRoomModal`, `addPollOptionRow`, `openPollModal`, `openSkillTransferModal`, `openSkillPreview`, `buildStockMetaPrompt`, `updateStockMediaUi`, `openStockModal`, `pickBestHandoffTarget`, `openQuotaEditModal`, `updateHandoffFilesUi`, `showHandoffProgress`, `onHandoffProgress`, `openHandoffModal`, `init`, `renderMonitor`, `loadSessionsInfo`, `renderSessions`, `showPublishFeedback`, `updatePublishMediaUi`, `isSystemDownloadNote`, `loadStockIntoPublish`, `selectPublishStock`, `ensurePublishShell`, `copyBtn`, `renderPublish`, `showTgFeedback`, `ensureTelegramShell`, `renderTgDetectedGroups`, `renderTelegram`, `render`
- `main.js` — `titleFromFilename`, `isPro`, `encryptSecret`, `decryptSecret`, `cleanUserAgent`, `getSkillsVaultDir`, `getAvatarsDir`, `syncKeepAlive`, `sanitizeFilename`, `parseProxyInput`, `flushSessionNetwork`, `applyProxyToAccount`, `applyProxyToSocialSession`, `applyAllProxies`, `configureSession`, `getSidebarWidth`, `getDownloadDir`, `getAccountTargetUrl`, `getViewBounds`, `getSocialViewBounds`, `layoutViews`, `matchAccountByLooseName`, `pushState`, `configureSocialSession`, `ensureSocialView`, `tryAutoCaptureAvatar`, `ensureView`, `activateAccount`, `closeAccountTab`, `clearAccountCookies`, `findAccountIdByWc`, `isErrorPageUrl`, `waitForMuseReady`, `sendPromptToMuse`, `runBroadcast`, `scanAccountApproval`, `runAutoApproveTick`, `probeAccountMonitor`, `runMonitorTick`, `probeAccountUsageDeep`, `generateMetadataWithMuse`, `visible`, `askAccountForTalkReply`, `attachFilesToWebContents`, `extractMentions`, `getDecryptedMasterToken`, `getAccountBotToken`, `rememberTgMessageOwner`, `sendDownloadMediaToTelegram`, `restoreMainWindow`, `runUpdateCheck`, `refreshTrayMenu`, `setupTray`, `sendSystemToTelegram`, `sendAsMuseToTelegram`, `notifyTelegramQuotaAlert`, `formatQuotaSummaryForTelegram`, `formatTelegramHelpText`, `runTelegramTalkChain`, `runTelegramDiscuss`, `runTelegramHandoff`, `handleTelegramMessage`, `createSplashWindow`, `createWindow`, `cleanUiLines`, `extractAfterPrompt`, `connectVpsById`
- `preload.js` — konfigurasi atau deklarasi objek

## Verifikasi Ruang Muse 0.3.0

- Windows x64 build 26300, Rust 1.101.0, WebView2 dan Node 24.22.1.
- `cargo test --manifest-path ruang-muse/Cargo.toml --offline --locked` — 7 lulus.
- `node --test ruang-muse/tests/page.test.mjs` — 3 lulus.
- `cargo build --manifest-path ruang-muse/Cargo.toml --features smoke --offline` dan eksekusi biner tes di profil terpisah — lulus untuk diskusi, jadwal, penghentian, riwayat, preset, Broadcast, antrean, kuota manual, estafet, penyimpanan Space dan pemulihan cadangan.
- `cargo rustc --manifest-path ruang-muse/Cargo.toml --offline --locked -- -C strip=symbols -C opt-level=1 -C debug-assertions=no` — build pribadi tanpa tanda tangan.
- Belum diuji dengan login Muse, kuota dari halaman asli, pengiriman nyata, bot nyata atau layanan PRO.
