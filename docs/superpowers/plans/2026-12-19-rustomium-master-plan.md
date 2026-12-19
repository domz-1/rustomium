# Rustomium — الخطة الشاملة متعددة المراحل (Master Phased Plan)

خطة تنفيذ متكاملة مقسمة إلى **4 مراحل (Phases / Waves)** بحيث تعمل كل حزمة داخل نفس المرحلة بالتوازي الكامل على أجهزة Ubuntu منفصلة عبر `/opencode-cloud-delegate` بدون أي تداخل في الملفات.

---

## Phase 1 (Wave 1) — النواة المستقلة (4 عمال متوازيين)
لا يوجد أي تداخل ملفات بين العمال الأربعة:

1. **Worker 1A — `rustomium-core`** (`crates/rustomium-core/**`)
   - `OmniboxResolver`: تحويل إدخال المستخدم ذكياً إلى URL صالح أو استعلام بحث (Google / DuckDuckGo / Kagi / مخصص) + معالجة `localhost` و`file://` و`rustomium://`.
   - `ProfileConfig` & `BrowserSettings`: إدارة الملفات الشخصية (Default, Work, Incognito) وتخصيص التبويبات (أفقية/عمودية)، وقت التجميد التلقائي للـ RAM، محرك البحث، إعدادات الدرع والذكاء الاصطناعي.
   - `BrowserEvent` و`TabId`/`WorkspaceId`/`ProfileId` مُنمّطة بـ `serde`.
   - اختبارات وحدة شاملة (>= 12 اختباراً).

2. **Worker 1B — `rustomium-shield`** (`crates/rustomium-shield/**`)
   - محرك حظر إعلانات وتتبع فائق السرعة بـ Rust (`ShieldEngine`):
     - دعم قواعد النطاقات (hosts style)، أنماط EasyList (`||domain.com^`, `@@||allow.com^` استثناءات)، وحظر المسارات التتبعية (`/analytics.js`, `/pixel`, UTM parameter stripping).
     - ترقية تلقائية `http://` → `https://` (`HttpsUpgrader`) مع استثناء `localhost` و`127.0.0.1`.
     - إحصائيات فورية لكل تبويب/موقع (`ShieldStats`: عدد الإعلانات والمتتبعات المحجوبة) + قائمة افتراضية مدمجة لأشهر نطاقات الإعلانات والتتبع.
   - اختبارات شاملة + اختبار أداء (benchmarks/unit assertions).

3. **Worker 1C — `rustomium-storage`** (`crates/rustomium-storage/**`)
   - طبقة تخزين SQLite مدمجة (`rusqlite` مع `bundled`) تدعم ملف على القرص أو `:memory:` (لوضع التصفح الخفي Incognito).
   - الجداول والعمليات الكاملة مع ترحيل تلقائي (Migrations):
     - **History:** إضافة زيارة، البحث الفوري (لـ Omnibox autocomplete)، حذف سجل، مسح آخر ساعة/الكل.
     - **Bookmarks:** مجلدات، إضافة/تعديل/حذف، بحث، استيراد/تصدير JSON.
     - **Downloads:** تسجيل التنزيلات وحالتها (InProgress/Completed/Failed/Cancelled).
     - **Sessions:** حفظ واستعادة التبويبات المفتوحة ومساحات العمل عند إغلاق/فتح المتصفح.
   - اختبارات شاملة على قاعدة بيانات `:memory:`.

4. **Worker 1D — `rustomium-extensions`** (`crates/rustomium-extensions/**`)
   - محلل ترويسات Userscripts القياسية (`// ==UserScript==` : `@name`, `@version`, `@match`, `@exclude`, `@run-at`).
   - محرك مطابقة أنماط الروابط (URL match patterns مثل `*://*.youtube.com/*`) وإرجاع قائمة السكريبتات وملفات CSS المخصصة المطابقة لأي URL.
   - تفعيل/تعطيل كل إضافة وحفظها وتحميلها من مجلد المستخدم.
   - اختبارات شاملة.

---

## Phase 2 (Wave 2) — الذكاء والتبويبات والشبكة وCDP (4 عمال متوازيين)
تعتمد على أنواع `rustomium-core` و `rustomium-shield` و `rustomium-storage`:

1. **Worker 2A — `rustomium-tabs`** (`crates/rustomium-tabs/**`)
   - إدارة التبويبات (إنشاء، إغلاق، تثبيت Pin، كتم الصوت Mute، تكرار، نقل بين المساحات، إعادة فتح آخر تبويب مغلق `Ctrl+Shift+T`).
   - مساحات العمل (Workspaces) + وضع العرض المقسم (Split View: تبويبان جنباً إلى جنب).
   - **Smart RAM Auto-Suspender:** تتبع آخر وقت نشاط لكل تبويب وتجميد التبويبات الخاملة تلقائياً (مع استثناء التبويب النشط والمثبتة والتي تشغّل صوتاً) وإعادة إيقاظها فور النقر.
   - اختبارات شاملة.

2. **Worker 2B — `rustomium-net`** (`crates/rustomium-net/**`)
   - عميل شبكة async بـ `reqwest` مدمج مع `rustomium-shield` (يفحص كل طلب عبر الدرع ويرقّي HTTPS قبل الإرسال).
   - مدير تنزيلات (`DownloadManager`) يدعم تنزيل الملفات مع متابعة التقدم (bytes downloaded / total)، الإلغاء، وحفظ المسار.
   - اختبارات شاملة (تشمل اختبارات حظر الطلبات بالدرع بدون حاجة للإنترنت).

3. **Worker 2C — `rustomium-ai`** (`crates/rustomium-ai/**`)
   - عميل شريط الذكاء الاصطناعي (`AiClient`) يدعم **Ollama المحلي** (`http://127.0.0.1:11434`) و **OpenAI-compatible APIs**.
   - قوالب ذكية جاهزة: تلخيص الصفحة الحالية (`summarize_page`)، استخراج النقاط الرئيسية، ترجمة النص، والدردشة الحرة مع سياق الصفحة (`chat_with_page`) مع قص ذكي للنصوص الطويلة (context budget).
   - اختبارات وحدة شاملة لتركيب الطلبات وقص السياق ومعالجة الاستجابات.

4. **Worker 2D — `rustomium-cdp`** (`crates/rustomium-cdp/**`)
   - أنواع رسائل Chrome DevTools Protocol (JSON-RPC Request/Response/Event) وموزّع أوامر (`CdpDispatcher`) يدعم:
     - `Browser.getVersion`, `Target.getTargets`, `Page.navigate`, `Runtime.evaluate`, `DOM.getDocument`, `Network.enable`.
   - اختبارات وحدة كاملة لجلسات CDP.

---

## Phase 3 (Wave 3) — واجهة المتصفح الحديثة (`rustomium-ui`)
1. **Worker 3A — `rustomium-ui`** (`crates/rustomium-ui/**`)
   - بروتوكول IPC مُنمّط (`UiCommand` من الواجهة إلى Rust، و `UiStateSnapshot` من Rust إلى الواجهة).
   - واجهة HTML/CSS/JS حديثة مدمجة (Zero external CDN, dark/light themes) تشمل:
     - شريط تبويبات قابل للتبديل بين **أفقي (Chrome style)** و **عمودي (Arc/Zen style)** + شريط **Workspaces**.
     - شريط عنوان **Omnibox** ذكي مع اقتراحات فورية من السجل والإشارات المرجعية.
     - شارة **Rustomium Shield** تعرض عدد الإعلانات المحجوبة مع زر تشغيل/إيقاف فوري.
     - لوحة أوامر سريعة **`Ctrl+K` Command Palette** للتنقل بين التبويبات والأوامر والمواقع.
     - لوحات جانبية منزلقة: **AI Sidebar**، الإشارات المرجعية، السجل، التنزيلات، الإضافات (Userscripts)، والإعدادات.
   - اختبارات شاملة لبروتوكول IPC وتوليد الأصول المدمجة.

---

## Phase 4 (Wave 4) — التطبيق التنفيذي الكامل (`rustomium-app`) + التكامل النهائي
1. **Worker 4A — `rustomium-app`** (`crates/rustomium-app/**`)
   - `AppController`: يربط جميع الحزم التسع في قلب واحد متكامل (Tab lifecycle + Shield + Storage + Extensions + AI + CDP + UI IPC).
   - **الوضع الرسومي (`--features gui`):** نافذة أصلية بـ `tao` + `wry` تعرض واجهة `rustomium-ui` وتفتح صفحات الويب الحقيقية مع حقن Userscripts/CSS وفلترة الروابط.
   - **وضع CLI / Headless:** تشغيل بدون شاشة (`--headless`, `--incognito`, `--profile`, `--url`, `--check-shield`, `--export-bookmarks`) لاختبار كل الميزات آلياً وفي CI.
   - اختبارات تكامل شاملة (End-to-End integration tests) + التحقق النهائي `cargo test --workspace` و `cargo clippy --workspace`.
