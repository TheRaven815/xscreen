#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    Tr,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Tr => "tr",
        }
    }

    pub fn from_code(s: &str) -> Self {
        if s.eq_ignore_ascii_case("tr") {
            Self::Tr
        } else {
            Self::En
        }
    }
}

pub struct Strings {
    pub lang: Lang,
}

impl Strings {
    pub const fn new(lang: Lang) -> Self {
        Self { lang }
    }

    #[inline]
    fn pick(&self, en: &'static str, tr: &'static str) -> &'static str {
        match self.lang {
            Lang::En => en,
            Lang::Tr => tr,
        }
    }

    // Window & Navigation
    pub fn tab_album(&self) -> &'static str {
        self.pick("Album", "Albüm")
    }
    pub fn tab_editor(&self) -> &'static str {
        self.pick("Editor", "Editör")
    }
    pub fn tab_settings(&self) -> &'static str {
        self.pick("Settings", "Ayarlar")
    }
    pub fn new_capture(&self) -> &'static str {
        self.pick("Capture", "Yakala")
    }
    pub fn new_capture_tip(&self) -> &'static str {
        self.pick("Start screen capture", "Ekran yakalamayı başlat")
    }
    pub fn theme_dark(&self) -> &'static str {
        self.pick("Dark", "Koyu")
    }
    pub fn theme_light(&self) -> &'static str {
        self.pick("Light", "Açık")
    }
    pub fn switch_theme_tip(&self) -> &'static str {
        self.pick("Switch dark / light theme", "Koyu / açık temayı değiştir")
    }
    pub fn dismiss(&self) -> &'static str {
        self.pick("Dismiss", "Kapat")
    }

    // Album
    pub fn search_hint(&self) -> &'static str {
        self.pick("Filter files…", "Dosya ara…")
    }
    pub fn clear_search(&self) -> &'static str {
        self.pick("Clear filter", "Filtreyi temizle")
    }
    pub fn refresh(&self) -> &'static str {
        self.pick("Refresh", "Yenile")
    }
    pub fn open_folder(&self) -> &'static str {
        self.pick("Folder", "Klasör")
    }
    pub fn open_folder_tip(&self) -> &'static str {
        self.pick(
            "Open capture folder in Explorer",
            "Kayıt klasörünü Gezgin'de aç",
        )
    }
    pub fn loading_captures(&self) -> &'static str {
        self.pick("Scanning capture folder…", "Kayıt klasörü taranıyor…")
    }
    pub fn empty_album_title(&self) -> &'static str {
        self.pick(
            "No saved captures yet",
            "Henüz kaydedilmiş ekran görüntüsü yok",
        )
    }
    pub fn empty_album_sub(&self) -> &'static str {
        self.pick(
            "Saved screenshots appear here automatically. Click any capture to preview it, or use Edit to annotate.",
            "Kaydedilen ekran görüntüleri burada listelenir. Herhangi bir görsele tıklayarak büyük önizleyebilir veya Düzenle ile açabilirsiniz.",
        )
    }
    pub fn preview_image(&self) -> &'static str {
        self.pick("Preview", "Önizle")
    }
    pub fn prev_image(&self) -> &'static str {
        self.pick("Previous (←)", "Önceki (←)")
    }
    pub fn next_image(&self) -> &'static str {
        self.pick("Next (→)", "Sonraki (→)")
    }
    pub fn close_preview(&self) -> &'static str {
        self.pick("Close (Esc)", "Kapat (Esc)")
    }
    pub fn no_matches(&self) -> &'static str {
        self.pick("No matching files", "Eşleşen dosya bulunamadı")
    }
    pub fn edit_image(&self) -> &'static str {
        self.pick("Edit", "Düzenle")
    }
    pub fn copy_image(&self) -> &'static str {
        self.pick("Copy", "Kopyala")
    }
    pub fn open_external(&self) -> &'static str {
        self.pick("Open externally", "Dışarıda aç")
    }
    pub fn delete(&self) -> &'static str {
        self.pick("Delete", "Sil")
    }
    pub fn recycle(&self) -> &'static str {
        self.pick("Move to Recycle Bin", "Geri Dönüşüm Kutusu’na taşı")
    }
    pub fn delete_permanently(&self) -> &'static str {
        self.pick("Delete permanently", "Kalıcı olarak sil")
    }
    pub fn recycle_failed(&self) -> &'static str {
        self.pick(
            "Windows couldn’t move this file to the Recycle Bin. Permanent deletion can’t be undone.",
            "Windows bu dosyayı Geri Dönüşüm Kutusu’na taşıyamadı. Kalıcı silme işlemi geri alınamaz.",
        )
    }
    pub fn file_changed(&self) -> &'static str {
        self.pick(
            "The file changed or is unavailable. Refresh the Album and try again.",
            "Dosya değişti veya dosyaya erişilemiyor. Albümü yenileyip tekrar deneyin.",
        )
    }
    pub fn deleting(&self) -> &'static str {
        self.pick("Deleting…", "Siliniyor…")
    }
    pub fn cancel(&self) -> &'static str {
        self.pick("Cancel", "İptal")
    }
    pub fn loading_thumb(&self) -> &'static str {
        self.pick("Loading…", "Yükleniyor…")
    }
    pub fn preview_unavailable(&self) -> &'static str {
        self.pick("Unavailable", "Okunamadı")
    }
    pub fn copied_notice(&self) -> &'static str {
        self.pick("Copied to clipboard", "Panoya kopyalandı")
    }
    pub fn shape_copied_notice(&self) -> &'static str {
        self.pick("Item copied", "Öğe kopyalandı")
    }
    pub fn saved_notice(&self) -> &'static str {
        self.pick("Saved changes", "Değişiklikler kaydedildi")
    }
    pub fn copied_and_saved_notice(&self) -> &'static str {
        self.pick(
            "Copied and saved as PNG",
            "Panoya kopyalandı ve PNG olarak kaydedildi",
        )
    }
    pub fn saved_copy_failed(&self) -> &'static str {
        self.pick(
            "PNG saved. Could not copy to the clipboard. Retry copying?",
            "PNG kaydedildi. Panoya kopyalanamadı. Kopyalama yeniden denensin mi?",
        )
    }
    pub fn copied_save_failed(&self) -> &'static str {
        self.pick(
            "Copied to the clipboard. Could not save the PNG. Retry saving?",
            "Panoya kopyalandı. PNG kaydedilemedi. Kayıt yeniden denensin mi?",
        )
    }
    pub fn save_failed(&self) -> &'static str {
        self.pick(
            "Could not save the PNG. Retry?",
            "PNG kaydedilemedi. Yeniden denensin mi?",
        )
    }
    pub fn export_failed(&self) -> &'static str {
        self.pick(
            "Could not copy or save the capture. Retry both?",
            "Görüntü kopyalanamadı ve kaydedilemedi. İki işlem de yeniden denensin mi?",
        )
    }
    pub fn saved_copy_notice(&self) -> &'static str {
        self.pick("Saved as new copy", "Yeni kopya olarak kaydedildi")
    }
    pub fn deleted_notice(&self) -> &'static str {
        self.pick("Capture deleted", "Görsel silindi")
    }
    pub fn status_tray_hint(&self) -> &'static str {
        self.pick(
            "Runs in system tray when closed",
            "Pencere kapatıldığında sistem tepsisinde çalışmaya devam eder",
        )
    }

    // Editor
    pub fn editor_empty_title(&self) -> &'static str {
        self.pick("No image loaded in Editor", "Editör'de açık görsel yok")
    }
    pub fn editor_empty_sub(&self) -> &'static str {
        self.pick(
            "Select a capture from Album, paste an image from clipboard (Ctrl+V), or start a new screen capture.",
            "Albüm'den bir görsel seçin, panodan yapıştırın (Ctrl+V) veya yeni ekran görüntüsü yakalayın.",
        )
    }
    pub fn paste_clipboard(&self) -> &'static str {
        self.pick("Paste clipboard (Ctrl+V)", "Panodan yapıştır (Ctrl+V)")
    }
    pub fn paste_short(&self) -> &'static str {
        self.pick("Paste", "Yapıştır")
    }
    pub fn browse_album(&self) -> &'static str {
        self.pick("Open from Album", "Albüm'den seç")
    }
    pub fn save(&self) -> &'static str {
        self.pick("Save", "Kaydet")
    }
    pub fn saved_short(&self) -> &'static str {
        self.pick("Saved", "Kaydedildi")
    }
    pub fn saving_short(&self) -> &'static str {
        self.pick("Saving…", "Kaydediliyor…")
    }
    pub fn discard(&self) -> &'static str {
        self.pick("Discard", "Vazgeç")
    }
    pub fn discard_tip(&self) -> &'static str {
        self.pick(
            "Discard unsaved changes and close image (Esc)",
            "Kaydedilmemiş değişiklikleri at ve görseli kapat (Esc)",
        )
    }
    pub fn close_image(&self) -> &'static str {
        self.pick("Close", "Kapat")
    }
    pub fn close_image_tip(&self) -> &'static str {
        self.pick(
            "Close image and return to Album (Esc)",
            "Görseli kapat ve Albüm'e dön (Esc)",
        )
    }
    pub fn save_tip(&self) -> &'static str {
        self.pick("Save (Ctrl+S)", "Kaydet (Ctrl+S)")
    }
    pub fn save_copy(&self) -> &'static str {
        self.pick("Save copy", "Kopya kaydet")
    }
    pub fn save_copy_tip(&self) -> &'static str {
        self.pick(
            "Save as a new PNG file in capture folder (Ctrl+Shift+S)",
            "Kayıt klasörüne yeni PNG olarak kaydet (Ctrl+Shift+S)",
        )
    }
    pub fn copy_tip(&self) -> &'static str {
        self.pick(
            "Copy edited image to clipboard (Ctrl+C)",
            "Düzenlenen görseli panoya kopyala (Ctrl+C)",
        )
    }
    pub fn clear_annotations_tip(&self) -> &'static str {
        self.pick("Remove all annotations", "Tüm çizimleri temizle")
    }
    pub fn undo_tip(&self) -> &'static str {
        self.pick("Undo (Ctrl+Z)", "Geri al (Ctrl+Z)")
    }
    pub fn redo_tip(&self) -> &'static str {
        self.pick("Redo (Ctrl+Y)", "İleri al (Ctrl+Y)")
    }
    pub fn fit_view(&self) -> &'static str {
        self.pick("Fit", "Sığdır")
    }
    pub fn unsaved_badge(&self) -> &'static str {
        self.pick("Modified", "Değiştirildi")
    }
    pub fn unsaved_changes(&self) -> &'static str {
        self.pick("Unsaved changes", "Kaydedilmemiş değişiklikler")
    }
    pub fn saving_image(&self) -> &'static str {
        self.pick("Saving image…", "Görsel kaydediliyor…")
    }
    pub fn discard_to_album(&self) -> &'static str {
        self.pick(
            "Save your changes before returning to the Album?",
            "Albüm’e dönmeden önce değişiklikleri kaydetmek istiyor musunuz?",
        )
    }
    pub fn save_before_exit(&self) -> &'static str {
        self.pick(
            "Save your changes before exiting xscreen?",
            "xscreen’den çıkmadan önce değişiklikleri kaydetmek istiyor musunuz?",
        )
    }
    pub fn save_capture_before_exit(&self) -> &'static str {
        self.pick(
            "Save the current capture with its annotations before exiting?",
            "Çıkmadan önce ekran görüntüsünü çizimlerle birlikte kaydetmek istiyor musunuz?",
        )
    }
    pub fn finishing_exports(&self) -> &'static str {
        self.pick(
            "Waiting for pending operations before exiting…",
            "Çıkmadan önce devam eden işlemlerin tamamlanması bekleniyor…",
        )
    }
    pub fn exit_cancelled(&self) -> &'static str {
        self.pick(
            "An operation didn’t finish. Exit cancelled.",
            "Bir işlem tamamlanamadı. Çıkış iptal edildi.",
        )
    }
    pub fn discard_to_replace(&self) -> &'static str {
        self.pick(
            "Save your changes before opening the next image?",
            "Yeni görseli açmadan önce değişiklikleri kaydetmek istiyor musunuz?",
        )
    }
    pub fn discard_changes(&self) -> &'static str {
        self.pick("Discard changes", "Değişiklikleri at")
    }
    pub fn clipboard_source(&self) -> &'static str {
        self.pick("Clipboard image", "Pano görseli")
    }
    pub fn new_capture_source(&self) -> &'static str {
        self.pick("New capture", "Yeni ekran görüntüsü")
    }

    // Tools & Properties
    pub fn tool_select(&self) -> &'static str {
        self.pick("Select / Move (V)", "Seç / Düzenle (V)")
    }
    pub fn tool_arrow(&self) -> &'static str {
        self.pick("Arrow (A)", "Ok (A)")
    }
    pub fn tool_line(&self) -> &'static str {
        self.pick("Line (L)", "Çizgi (L)")
    }
    pub fn tool_rect(&self) -> &'static str {
        self.pick("Rectangle (R)", "Dikdörtgen (R)")
    }
    pub fn tool_ellipse(&self) -> &'static str {
        self.pick("Ellipse (E)", "Elips (E)")
    }
    pub fn tool_triangle(&self) -> &'static str {
        self.pick("Triangle", "Üçgen")
    }
    pub fn tool_pen(&self) -> &'static str {
        self.pick("Pen (P)", "Kalem (P)")
    }
    pub fn tool_marker(&self) -> &'static str {
        self.pick("Highlighter (H)", "Fosforlu Kalem (H)")
    }
    pub fn tool_text(&self) -> &'static str {
        self.pick("Text (T)", "Metin (T)")
    }
    pub fn tool_number(&self) -> &'static str {
        self.pick("Step Number (N)", "Adım Numarası (N)")
    }
    pub fn tool_blur(&self) -> &'static str {
        self.pick(
            "Blur / Mosaic / Redact (B)",
            "Bulanıklaştır / Mozaik / Karart (B)",
        )
    }
    pub fn tool_crop(&self) -> &'static str {
        self.pick("Crop (C)", "Kırp (C)")
    }
    pub fn blur_soft(&self) -> &'static str {
        self.pick("Soft blur", "Yumuşak bulanıklık")
    }
    pub fn blur_mosaic(&self) -> &'static str {
        self.pick("Mosaic", "Mozaik (Piksel)")
    }
    pub fn blur_heavy(&self) -> &'static str {
        self.pick("Heavy blur", "Yoğun bulanıklık")
    }
    pub fn blur_redact(&self) -> &'static str {
        self.pick("Redact", "Karart")
    }
    pub fn redact_tip(&self) -> &'static str {
        self.pick(
            "Drag to cover an area with solid black. The exported image contains only black pixels there.",
            "Gizlemek istediğiniz alanı sürükleyerek seçin. Çıktıda bu alan tamamen siyah olur.",
        )
    }
    pub fn prop_stroke(&self) -> &'static str {
        self.pick("Size", "Boyut")
    }
    pub fn prop_text_size(&self) -> &'static str {
        self.pick("Font", "Punto")
    }
    pub fn prop_fill(&self) -> &'static str {
        self.pick("Fill", "Dolgu")
    }
    pub fn prop_outline(&self) -> &'static str {
        self.pick("Outline", "Çizgi")
    }
    pub fn prop_selected(&self) -> &'static str {
        self.pick("Selected:", "Seçili:")
    }
    pub fn prop_duplicate(&self) -> &'static str {
        self.pick("Duplicate", "Çoğalt")
    }
    pub fn prop_delete_item(&self) -> &'static str {
        self.pick("Delete (Del)", "Sil (Del)")
    }
    pub fn prop_edit_text(&self) -> &'static str {
        self.pick("Edit text", "Metni düzenle")
    }
    pub fn prop_edit_text_tip(&self) -> &'static str {
        self.pick(
            "Edit selected text (Enter or double-click)",
            "Seçili metni düzenle (Enter veya çift tıkla)",
        )
    }
    pub fn prop_number_start(&self) -> &'static str {
        self.pick("Start at", "Başlangıç")
    }
    pub fn prop_number_value(&self) -> &'static str {
        self.pick("Number", "Sayı")
    }
    pub fn prop_number_reset_tip(&self) -> &'static str {
        self.pick("Reset counter to 1", "Sayacı 1'e sıfırla")
    }
    pub fn prop_rotate_reset_tip(&self) -> &'static str {
        self.pick("Reset rotation to 0°", "Açıyı 0° yap")
    }
    pub fn prop_select_hint(&self) -> &'static str {
        self.pick(
            "Click any item to move, resize, rotate, or double-click text to edit",
            "Taşımak, boyutlandırmak, döndürmek için elemana tıklayın; metni düzenlemek için çift tıklayın",
        )
    }
    pub fn crop_apply(&self) -> &'static str {
        self.pick("Apply crop", "Kırpmayı uygula")
    }
    pub fn crop_hint(&self) -> &'static str {
        self.pick(
            "Drag on image to select crop area",
            "Kırpılacak alanı seçmek için görsel üzerinde sürükleyin",
        )
    }
    pub fn text_placeholder(&self) -> &'static str {
        self.pick("Type text…", "Metin yazın…")
    }
    pub fn color_tip(&self) -> &'static str {
        self.pick("Color", "Renk")
    }
    pub fn window_pick_badge(&self, w: u32, h: u32) -> String {
        match self.lang {
            Lang::En => format!("Window · {w} × {h}  (Click)"),
            Lang::Tr => format!("Pencere · {w} × {h}  (Tıkla)"),
        }
    }

    // Time & Error messages
    pub fn time_now(&self) -> &'static str {
        self.pick("now", "şimdi")
    }
    pub fn time_mins_ago(&self, m: u64) -> String {
        match self.lang {
            Lang::En => format!("{m}m ago"),
            Lang::Tr => format!("{m}dk önce"),
        }
    }
    pub fn time_hours_ago(&self, h: u64) -> String {
        match self.lang {
            Lang::En => format!("{h}h ago"),
            Lang::Tr => format!("{h}sa önce"),
        }
    }
    pub fn time_days_ago(&self, d: u64) -> String {
        match self.lang {
            Lang::En => format!("{d}d ago"),
            Lang::Tr => format!("{d}g önce"),
        }
    }
    pub fn time_months_ago(&self, mo: u64) -> String {
        match self.lang {
            Lang::En => format!("{mo}mo ago"),
            Lang::Tr => format!("{mo}ay önce"),
        }
    }
    pub fn err_clipboard_busy(&self) -> &'static str {
        self.pick("Clipboard is busy.", "Pano şu anda meşgul.")
    }
    pub fn err_clipboard_unsupported(&self) -> &'static str {
        self.pick(
            "Unsupported clipboard bitmap.",
            "Desteklenmeyen pano görseli.",
        )
    }
    pub fn err_clipboard_no_image(&self) -> &'static str {
        self.pick(
            "Clipboard does not contain an image.",
            "Panoda görsel bulunamadı.",
        )
    }
    pub fn err_copy_failed(&self) -> &'static str {
        self.pick(
            "Could not copy image to clipboard.",
            "Görsel panoya kopyalanamadı.",
        )
    }
    pub fn err_save_settings(&self) -> &'static str {
        self.pick("Could not save settings.", "Ayarlar kaydedilemedi.")
    }
    pub fn err_startup_failed(&self) -> &'static str {
        self.pick(
            "Could not update startup setting.",
            "Başlangıç ayarı güncellenemedi.",
        )
    }
    pub fn err_delete_file(&self, e: &dyn std::fmt::Display) -> String {
        match self.lang {
            Lang::En => format!("Could not delete file: {e}"),
            Lang::Tr => format!("Dosya silinemedi: {e}"),
        }
    }
    pub fn err_save_file(&self, e: &dyn std::fmt::Display) -> String {
        match self.lang {
            Lang::En => format!("Could not save file: {e}"),
            Lang::Tr => format!("Dosya kaydedilemedi: {e}"),
        }
    }
    pub fn err_read_folder(&self) -> &'static str {
        self.pick(
            "Could not read capture folder. Check path and permissions in Settings, then Refresh.",
            "Kayıt klasörü okunamadı. Ayarlar'dan yolu ve izinleri kontrol edip Yenile'ye tıklayın.",
        )
    }

    // Settings
    pub fn sec_general(&self) -> &'static str {
        self.pick("General", "Genel")
    }
    pub fn sec_capture(&self) -> &'static str {
        self.pick("Capture & Shortcut", "Yakalama ve Kısayol")
    }
    pub fn sec_storage(&self) -> &'static str {
        self.pick("Storage & Clipboard", "Depolama ve Pano")
    }
    pub fn sec_updates(&self) -> &'static str {
        self.pick("Updates", "Güncellemeler")
    }
    pub fn auto_check_updates(&self) -> &'static str {
        self.pick(
            "Check for updates automatically",
            "Güncellemeleri otomatik denetle",
        )
    }
    pub fn auto_check_updates_desc(&self) -> &'static str {
        self.pick(
            "Check GitHub at startup and every 6 hours. Downloads are manual.",
            "Açılışta ve 6 saatte bir GitHub’ı denetler. İndirmeyi siz başlatırsınız.",
        )
    }
    pub fn update_installed(&self, version: &str) -> String {
        format!("{} v{version}", self.pick("Installed:", "Yüklü sürüm:"))
    }
    pub fn update_check(&self) -> &'static str {
        self.pick("Check for updates", "Güncellemeleri denetle")
    }
    pub fn update_checking(&self) -> &'static str {
        self.pick("Checking GitHub…", "GitHub denetleniyor…")
    }
    pub fn update_current(&self) -> &'static str {
        self.pick("xscreen is up to date.", "xscreen güncel.")
    }
    pub fn update_no_release(&self) -> &'static str {
        self.pick(
            "No stable release on GitHub yet.",
            "GitHub’da henüz kararlı sürüm yok.",
        )
    }
    pub fn update_available(&self, tag: &str) -> String {
        match self.lang {
            Lang::En => format!("{tag} is available."),
            Lang::Tr => format!("{tag} sürümü hazır."),
        }
    }
    pub fn update_notice(&self) -> &'static str {
        self.pick("Update available", "Güncelleme var")
    }
    pub fn update_notes(&self) -> &'static str {
        self.pick("Release notes", "Sürüm notları")
    }
    pub fn update_releases(&self) -> &'static str {
        self.pick("Open GitHub Releases", "GitHub sürümlerini aç")
    }
    pub fn update_download(&self) -> &'static str {
        self.pick("Download update", "Güncellemeyi indir")
    }
    pub fn update_downloading(&self, tag: &str) -> String {
        match self.lang {
            Lang::En => format!("Downloading and verifying {tag}…"),
            Lang::Tr => format!("{tag} indiriliyor ve doğrulanıyor…"),
        }
    }
    pub fn update_ready(&self, tag: &str) -> String {
        match self.lang {
            Lang::En => format!("{tag} verified. Install to restart xscreen."),
            Lang::Tr => format!("{tag} doğrulandı. Kurulum xscreen’i yeniden başlatır."),
        }
    }
    pub fn update_install(&self) -> &'static str {
        self.pick("Install and restart", "Kur ve yeniden başlat")
    }
    pub fn update_blocked(&self) -> &'static str {
        self.pick(
            "Save or discard Editor changes and finish any active capture or edit before installing.",
            "Kurulumdan önce Editör değişikliklerini kaydet veya at; açık yakalama ya da düzenlemeyi bitir.",
        )
    }
    pub fn update_failure(&self, failure: crate::update::Failure) -> &'static str {
        use crate::update::Failure;
        match failure {
            Failure::Network => self.pick(
                "Could not reach GitHub. Check your connection and try again.",
                "GitHub’a ulaşılamadı. Bağlantını kontrol edip tekrar dene.",
            ),
            Failure::RateLimited => self.pick(
                "GitHub refused the request. Try again later.",
                "GitHub isteği reddetti. Daha sonra tekrar dene.",
            ),
            Failure::Release => self.pick(
                "No usable Windows x64 package found. Check GitHub Releases.",
                "Kullanılabilir Windows x64 paketi bulunamadı. GitHub sürümlerini kontrol et.",
            ),
            Failure::Integrity => self.pick(
                "Verification failed. No files were replaced. Try downloading again.",
                "Doğrulama başarısız. Uygulama dosyası değiştirilmedi. Tekrar indirmeyi dene.",
            ),
            Failure::Storage => self.pick(
                "Could not stage the update. Check free space and write access to the xscreen folder.",
                "Güncelleme hazırlanamadı. Boş alanı ve xscreen klasörünün yazma iznini kontrol et.",
            ),
            Failure::PermissionDenied => self.pick(
                "Cannot write to the xscreen folder (administrator permission required). Move the portable EXE to a writable folder, or install xscreen with the Setup installer.",
                "xscreen klasörüne yazma izni yok (yönetici izni gerekiyor). Taşınabilir EXE’yi yazılabilir bir klasöre taşıyın veya Kurulum (Setup) sürümünü kullanın.",
            ),
            Failure::Worker => self.pick(
                "The update task stopped. Try again.",
                "Güncelleme işlemi durdu. Tekrar dene.",
            ),
        }
    }
    pub fn update_install_failed(&self, asset: &str) -> String {
        match self.lang {
            Lang::En => format!(
                "Could not finish the update. You can download {asset} from GitHub Releases and replace the old file after closing xscreen."
            ),
            Lang::Tr => format!(
                "Güncelleme tamamlanamadı. GitHub sürümlerinden {asset} dosyasını indirip xscreen kapalıyken eski dosyanın yerine koyabilirsin."
            ),
        }
    }
    pub fn update_setup_failed(&self, asset: &str) -> String {
        match self.lang {
            Lang::En => format!(
                "Could not start the update installer. You can download {asset} from GitHub Releases and run it manually."
            ),
            Lang::Tr => format!(
                "Güncelleme kurulumu başlatılamadı. GitHub sürümlerinden {asset} dosyasını indirip elle çalıştırabilirsin."
            ),
        }
    }
    pub fn update_backup_path(&self, path: &str) -> String {
        match self.lang {
            Lang::En => format!(
                "\n\nThe previous EXE could not be restored automatically. A backup is at:\n{path}"
            ),
            Lang::Tr => format!("\n\nEski EXE otomatik geri yüklenemedi. Yedek dosya:\n{path}"),
        }
    }
    pub fn lbl_language(&self) -> &'static str {
        self.pick("Interface language", "Arayüz dili")
    }
    pub fn desc_language(&self) -> &'static str {
        self.pick(
            "Applies to main window, editor, capture toolbar, and tray menu",
            "Ana pencere, editör, yakalama çubuğu ve tepsi menüsüne uygulanır",
        )
    }
    pub fn lbl_theme(&self) -> &'static str {
        self.pick("Appearance theme", "Görünüm teması")
    }
    pub fn desc_theme(&self) -> &'static str {
        self.pick(
            "Synchronized across studio, capture toolbar, and system tray",
            "Stüdyo, yakalama araç çubuğu ve sistem tepsisi genelinde eşzamanlıdır",
        )
    }
    pub fn lbl_startup(&self) -> &'static str {
        self.pick("Launch at Windows sign-in", "Windows açılışında başlat")
    }
    pub fn desc_startup(&self) -> &'static str {
        self.pick(
            "Start silently in the system tray when you log in",
            "Oturum açıldığında sistem tepsisinde hazır bekler",
        )
    }
    pub fn lbl_hotkey(&self) -> &'static str {
        self.pick("Global capture shortcut", "Genel yakalama kısayolu")
    }
    pub fn applying(&self) -> &'static str {
        self.pick("Applying…", "Uygulanıyor…")
    }
    pub fn hotkey_press_keys(&self) -> &'static str {
        self.pick("Press keys…", "Tuşlara bas…")
    }
    pub fn hotkey_recording_hint(&self) -> &'static str {
        self.pick(
            "Press any key or combination · Esc to cancel",
            "İstediğin tuşa veya kombinasyona bas · İptal için Esc",
        )
    }
    pub fn hotkey_record_tip(&self) -> &'static str {
        self.pick(
            "Click and press any key or combination",
            "Tıkla ve istediğin tuşa veya kombinasyona bas",
        )
    }
    pub fn hotkey_click_to_set(&self) -> &'static str {
        self.pick("Set shortcut…", "Kısayol ata…")
    }
    pub fn hotkey_reset(&self) -> &'static str {
        self.pick("Reset", "Sıfırla")
    }
    pub fn hotkey_reset_tip(&self) -> &'static str {
        self.pick(
            "Reset shortcut to Print Screen",
            "Kısayolu Print Screen olarak sıfırla",
        )
    }
    pub fn active_prefix(&self) -> &'static str {
        self.pick("Active:", "Aktif:")
    }
    pub fn none(&self) -> &'static str {
        self.pick("Unavailable", "Yok")
    }
    pub fn lbl_cursor(&self) -> &'static str {
        self.pick("Include mouse cursor", "Fare imlecini dahil et")
    }
    pub fn desc_cursor(&self) -> &'static str {
        self.pick(
            "Composite the active cursor icon onto captured screenshots",
            "Yakalama anındaki fare imlecini ekran görüntüsüne işler",
        )
    }
    pub fn lbl_magnifier(&self) -> &'static str {
        self.pick("Show pixel magnifier", "Seçim büyütecini göster")
    }
    pub fn desc_magnifier(&self) -> &'static str {
        self.pick(
            "Show zoomed pixel grid and HEX color next to the cursor",
            "Alan seçerken imleç yanında piksel ızgarası ve HEX kodu gösterir",
        )
    }
    pub fn lbl_save_folder(&self) -> &'static str {
        self.pick("Capture folder", "Kayıt klasörü")
    }
    pub fn desc_save_folder(&self) -> &'static str {
        self.pick(
            "Leave empty to use default Pictures\\xscreen directory",
            "Boş bırakıldığında varsayılan Pictures\\xscreen klasörü kullanılır",
        )
    }
    pub fn lbl_copy_png(&self) -> &'static str {
        self.pick(
            "Write PNG format to clipboard",
            "Panoya PNG formatında da yaz",
        )
    }
    pub fn desc_copy_png(&self) -> &'static str {
        self.pick(
            "Keeps lossless PNG data alongside standard bitmap on clipboard",
            "Standart bitmap'in yanında kayıpsız PNG verisini de panoya ekler",
        )
    }
    pub fn lbl_copy_and_save(&self) -> &'static str {
        self.pick(
            "Auto-save file when copying",
            "Kopyalarken otomatik dosyaya kaydet",
        )
    }
    pub fn desc_copy_and_save(&self) -> &'static str {
        self.pick(
            "Copying a capture (Enter or Ctrl+C) also saves a PNG",
            "Yakalamayı kopyalarken (Enter veya Ctrl+C) PNG dosyası da kaydeder",
        )
    }
    pub fn lbl_save_original(&self) -> &'static str {
        self.pick(
            "Save original to Album on edit",
            "Editöre geçerken orijinali albüme kaydet",
        )
    }
    pub fn desc_save_original(&self) -> &'static str {
        self.pick(
            "Saves a separate copy with blurred and redacted areas visible. Off by default.",
            "Bulanıklaştırılan ve karartılan alanların açıkça göründüğü ayrı bir kopya kaydeder. Varsayılan olarak kapalıdır.",
        )
    }

    // Capture Toolbar Customization
    pub fn sec_capture_toolbar(&self) -> &'static str {
        self.pick("Capture Toolbar", "Yakalama Araç Çubuğu")
    }
    pub fn desc_capture_toolbar(&self) -> &'static str {
        self.pick(
            "Pick an anchor corner, assign tools to its horizontal or vertical bar, or hide unused buttons.",
            "Bir köşe seçin, araçları o köşenin yatay veya dikey çubuğuna yerleştirin ya da istemediklerinizi gizleyin.",
        )
    }
    pub fn toolbar_corner_label(&self) -> &'static str {
        self.pick("Anchor corner", "Çubuk köşesi")
    }
    pub fn toolbar_corner_tl(&self) -> &'static str {
        self.pick("Top-Left", "Sol Üst")
    }
    pub fn toolbar_corner_tr(&self) -> &'static str {
        self.pick("Top-Right", "Sağ Üst")
    }
    pub fn toolbar_corner_bl(&self) -> &'static str {
        self.pick("Bottom-Left", "Sol Alt")
    }
    pub fn toolbar_corner_br(&self) -> &'static str {
        self.pick("Bottom-Right", "Sağ Alt")
    }
    pub fn toolbar_slot_horizontal(&self) -> &'static str {
        self.pick("Horiz", "Yatay")
    }
    pub fn toolbar_slot_vertical(&self) -> &'static str {
        self.pick("Vert", "Dikey")
    }
    pub fn toolbar_slot_hidden(&self) -> &'static str {
        self.pick("Hide", "Gizli")
    }
    pub fn toolbar_preset_l(&self) -> &'static str {
        self.pick("L-Layout", "L Düzeni")
    }
    pub fn toolbar_preset_l_tip(&self) -> &'static str {
        self.pick(
            "Place drawing tools vertically and actions horizontally at the selected corner",
            "Çizim araçlarını dikey, işlem tuşlarını yatay çubuğa yerleştir",
        )
    }
    pub fn toolbar_reset(&self) -> &'static str {
        self.pick("Reset", "Sıfırla")
    }
    pub fn toolbar_reset_tip(&self) -> &'static str {
        self.pick(
            "Reset capture toolbar corner and tools to defaults",
            "Araç çubuğu köşesini ve tüm araçları varsayılana sıfırla",
        )
    }
    pub fn toolbar_group_annotations(&self) -> &'static str {
        self.pick("Annotation tools", "Çizim araçları")
    }
    pub fn toolbar_group_actions(&self) -> &'static str {
        self.pick("History & actions", "Geçmiş ve işlemler")
    }
    pub fn toolbar_preview_hint(&self) -> &'static str {
        self.pick(
            "Click any corner on the preview to switch anchor",
            "Köşeyi değiştirmek için önizlemedeki köşelerden birine tıklayın",
        )
    }
    pub fn pin_short(&self) -> &'static str {
        self.pick("Pin", "Sabitle")
    }
    pub fn pin_tip(&self) -> &'static str {
        self.pick("Pin to screen (Ctrl+P)", "Ekrana sabitle (Ctrl+P)")
    }
    pub fn pin_always_on_top(&self) -> &'static str {
        self.pick("Always on top", "Her zaman üstte")
    }
    pub fn queue_full(&self) -> &'static str {
        self.pick(
            "Image jobs are busy. Try again shortly.",
            "Görüntü işlemleri sürüyor. Biraz sonra tekrar deneyin.",
        )
    }
    pub fn pin_zoom_reset(&self) -> &'static str {
        self.pick("Reset zoom (100%)", "Boyutu sıfırla (%100)")
    }
    pub fn pin_opacity(&self) -> &'static str {
        self.pick("Opacity", "Opaklık")
    }
    pub fn pin_close(&self) -> &'static str {
        self.pick("Close pin (Esc)", "Sabiti kapat (Esc)")
    }
    pub fn pin_close_all(&self) -> &'static str {
        self.pick("Close all pins", "Tüm sabitleri kapat")
    }
    pub fn toolbar_all_hidden_hint(&self) -> &'static str {
        self.pick(
            "All buttons are hidden. Shortcuts (Enter, Ctrl+P, Ctrl+S, Ctrl+E, Esc) still work.",
            "Tüm tuşlar gizli. Kısayollar (Enter, Ctrl+P, Ctrl+S, Ctrl+E, Esc) çalışmaya devam eder.",
        )
    }
    pub fn capture_item_label(&self, item: crate::config::CaptureToolItem) -> &'static str {
        use crate::config::CaptureToolItem;
        match item {
            CaptureToolItem::Select => self.pick("Select / Move", "Seç / Taşı"),
            CaptureToolItem::Arrow => self.pick("Arrow", "Ok"),
            CaptureToolItem::Line => self.pick("Line", "Çizgi"),
            CaptureToolItem::Shapes => self.pick("Shapes", "Şekiller"),
            CaptureToolItem::Pen => self.pick("Pen", "Kalem"),
            CaptureToolItem::Marker => self.pick("Highlighter", "Fosforlu Kalem"),
            CaptureToolItem::Text => self.pick("Text", "Metin"),
            CaptureToolItem::Number => self.pick("Step Number", "Adım Numarası"),
            CaptureToolItem::Blur => {
                self.pick("Blur / Mosaic / Redact", "Bulanıklaştır / Mozaik / Karart")
            }
            CaptureToolItem::Color => self.pick("Color", "Renk"),
            CaptureToolItem::Undo => self.pick("Undo", "Geri Al"),
            CaptureToolItem::Redo => self.pick("Redo", "İleri Al"),
            CaptureToolItem::Studio => self.pick("Open in Editor", "Editör'de Aç"),
            CaptureToolItem::Pin => self.pick("Pin to screen", "Ekrana sabitle"),
            CaptureToolItem::Copy => self.pick("Copy", "Kopyala"),
            CaptureToolItem::Save => self.pick("Save", "Kaydet"),
            CaptureToolItem::Close => self.pick("Cancel / Close", "İptal / Kapat"),
        }
    }

    // Tray menu
    pub fn tray_capture(&self) -> &'static str {
        self.pick("Take screenshot", "Ekran görüntüsü al")
    }
    pub fn tray_studio(&self) -> &'static str {
        self.pick("Open xscreen", "xscreen'i aç")
    }
    pub fn tray_folder(&self) -> &'static str {
        self.pick("Open capture folder", "Kayıt klasörünü aç")
    }
    pub fn tray_settings(&self) -> &'static str {
        self.pick("Settings", "Ayarlar")
    }
    pub fn tray_exit(&self) -> &'static str {
        self.pick("Exit", "Çıkış")
    }

    // Tray notifications
    pub fn notify_started(&self, hotkey: &str) -> String {
        match self.lang {
            Lang::En => format!(
                "xscreen is ready. Press {hotkey} or click the tray icon to take a screenshot."
            ),
            Lang::Tr => format!(
                "xscreen hazır. Ekran görüntüsü almak için {hotkey} tuşuna basabilir veya tepsi simgesine tıklayabilirsin."
            ),
        }
    }
    pub fn notify_updated(&self, version: &str) -> String {
        match self.lang {
            Lang::En => format!("Updated to v{version}. xscreen is ready in the system tray."),
            Lang::Tr => format!("v{version} sürümüne güncellendi. xscreen sistem tepsisinde hazır."),
        }
    }
    pub fn notify_hotkey_fallback(&self, fallback: &str) -> String {
        match self.lang {
            Lang::En => format!(
                "Shortcut in use. {fallback} is active. Exclusive fullscreen games need the tray menu."
            ),
            Lang::Tr => format!(
                "Kısayol kullanımda. {fallback} etkinleştirildi. Tam ekran oyunlar için tepsi menüsünü kullanabilirsin."
            ),
        }
    }
    pub fn notify_hotkey_none(&self) -> &'static str {
        self.pick(
            "Shortcuts are in use. Pick another from the tray Settings menu.",
            "Kısayollar kullanımda. Tepsideki Ayarlar menüsünden başka bir kısayol seçebilirsin.",
        )
    }

    // Multi-selection, alignment, grouping, layers, locking (42)
    pub fn multi_selected(&self, count: usize) -> String {
        match self.lang {
            Lang::En => format!("{count} selected"),
            Lang::Tr => format!("{count} seçili"),
        }
    }
    pub fn prop_lock(&self) -> &'static str {
        self.pick("Lock", "Kilitle")
    }
    pub fn prop_unlock(&self) -> &'static str {
        self.pick("Unlock", "Kilidi aç")
    }
    pub fn prop_lock_tip(&self) -> &'static str {
        self.pick("Lock selected (Ctrl+L)", "Seçileni kilitle (Ctrl+L)")
    }
    pub fn prop_unlock_tip(&self) -> &'static str {
        self.pick("Unlock selected (Ctrl+L)", "Seçilenin kilidini aç (Ctrl+L)")
    }
    pub fn prop_locked_badge(&self) -> &'static str {
        self.pick("Locked", "Kilitli")
    }
    pub fn prop_group(&self) -> &'static str {
        self.pick("Group", "Grupla")
    }
    pub fn prop_group_tip(&self) -> &'static str {
        self.pick("Group selected items (Ctrl+G)", "Seçili öğeleri grupla (Ctrl+G)")
    }
    pub fn prop_ungroup(&self) -> &'static str {
        self.pick("Ungroup", "Grubu çöz")
    }
    pub fn prop_ungroup_tip(&self) -> &'static str {
        self.pick("Ungroup selected items (Ctrl+Shift+G)", "Seçili grubu çöz (Ctrl+Shift+G)")
    }
    pub fn prop_align(&self) -> &'static str {
        self.pick("Align", "Hizala")
    }
    pub fn prop_align_tip(&self) -> &'static str {
        self.pick("Align or distribute selected items", "Seçili öğeleri hizala veya dağıt")
    }
    pub fn align_left(&self) -> &'static str {
        self.pick("Align left", "Sola hizala")
    }
    pub fn align_center_h(&self) -> &'static str {
        self.pick("Align horizontal center", "Yatay ortala")
    }
    pub fn align_right(&self) -> &'static str {
        self.pick("Align right", "Sağa hizala")
    }
    pub fn align_top(&self) -> &'static str {
        self.pick("Align top", "Üste hizala")
    }
    pub fn align_center_v(&self) -> &'static str {
        self.pick("Align vertical center", "Dikey ortala")
    }
    pub fn align_bottom(&self) -> &'static str {
        self.pick("Align bottom", "Alta hizala")
    }
    pub fn distribute_h(&self) -> &'static str {
        self.pick("Distribute horizontally", "Yatay eşit dağıt")
    }
    pub fn distribute_v(&self) -> &'static str {
        self.pick("Distribute vertically", "Dikey eşit dağıt")
    }
    pub fn prop_layers(&self) -> &'static str {
        self.pick("Order", "Sıra")
    }
    pub fn prop_layers_tip(&self) -> &'static str {
        self.pick("Layer order (Ctrl+[ / Ctrl+])", "Katman sırası (Ctrl+[ / Ctrl+])")
    }
    pub fn layer_front(&self) -> &'static str {
        self.pick("Bring to front", "En öne getir")
    }
    pub fn layer_forward(&self) -> &'static str {
        self.pick("Bring forward", "Bir öne getir")
    }
    pub fn layer_backward(&self) -> &'static str {
        self.pick("Send backward", "Bir arkaya gönder")
    }
    pub fn layer_back(&self) -> &'static str {
        self.pick("Send to back", "En arkaya gönder")
    }

    // Editable projects & optional recovery (40)
    pub fn project_menu(&self) -> &'static str {
        self.pick("Project", "Proje")
    }
    pub fn project_menu_tip(&self) -> &'static str {
        self.pick(
            "Open or save editable .xscreen project",
            "Düzenlenebilir .xscreen projesi aç veya kaydet",
        )
    }
    pub fn project_open(&self) -> &'static str {
        self.pick("Open project…", "Proje aç…")
    }
    pub fn project_save(&self) -> &'static str {
        self.pick("Save project", "Projeyi kaydet")
    }
    pub fn project_save_as(&self) -> &'static str {
        self.pick("Save project as…", "Projeyi farklı kaydet…")
    }
    pub fn project_file_filter(&self) -> &'static str {
        self.pick("xscreen Project (*.xscreen)", "xscreen Projesi (*.xscreen)")
    }
    pub fn project_raw_hint(&self) -> &'static str {
        self.pick(
            ".xscreen keeps editable layers & raw image. Export PNG to share safely.",
            ".xscreen düzenlenebilir katmanları ve ham görüntüyü saklar. Paylaşmak için PNG dışa aktarın.",
        )
    }
    pub fn project_badge(&self) -> &'static str {
        self.pick("Editable project (.xscreen)", "Düzenlenebilir proje (.xscreen)")
    }
    pub fn project_raw_badge(&self) -> &'static str {
        self.pick(
            "Project (.xscreen) · contains raw image",
            "Proje (.xscreen) · ham görüntü içerir",
        )
    }
    pub fn project_saved_notice(&self) -> &'static str {
        self.pick("Project saved (.xscreen)", "Proje kaydedildi (.xscreen)")
    }
    pub fn project_saved_raw_notice(&self) -> &'static str {
        self.pick(
            "Project saved (.xscreen) with raw image — export PNG before sharing",
            "Proje ham görüntüyle kaydedildi (.xscreen) — paylaşmadan önce PNG dışa aktarın",
        )
    }
    pub fn project_opened_notice(&self) -> &'static str {
        self.pick("Editable project opened", "Düzenlenebilir proje açıldı")
    }
    pub fn project_recovered_notice(&self) -> &'static str {
        self.pick("Unsaved project recovered", "Kaydedilmemiş proje kurtarıldı")
    }
    pub fn recovery_banner_text(&self) -> &'static str {
        self.pick(
            "An unsaved project from the previous session can be recovered.",
            "Önceki oturumdan kaydedilmemiş bir proje kurtarılabilir.",
        )
    }
    pub fn recovery_recover(&self) -> &'static str {
        self.pick("Recover", "Kurtar")
    }
    pub fn crop_reset(&self) -> &'static str {
        self.pick("Reset crop", "Kırpmayı sıfırla")
    }
    pub fn lbl_privacy_mode(&self) -> &'static str {
        self.pick("Privacy mode", "Gizlilik modu")
    }
    pub fn desc_privacy_mode(&self) -> &'static str {
        self.pick(
            "Disables automatic crash recovery and saving unredacted originals to disk",
            "Otomatik kurtarmayı ve karartılmamış orijinalleri diske kaydetmeyi kapatır",
        )
    }
    pub fn lbl_auto_recovery(&self) -> &'static str {
        self.pick("Optional crash recovery", "İsteğe bağlı kurtarma")
    }
    pub fn desc_auto_recovery(&self) -> &'static str {
        self.pick(
            "Periodically saves an editable local recovery copy while editing; deleted on save or exit (off in privacy mode)",
            "Düzenlerken yerel bir kurtarma kopyası tutar; kaydetme veya çıkışta silinir (gizlilik modunda kapalıdır)",
        )
    }

    // Repeat last region & delayed capture (41)
    pub fn repeat_last_region(&self) -> &'static str {
        self.pick("Repeat last region", "Son bölgeyi tekrar yakala")
    }
    pub fn repeat_last_region_tip(&self) -> &'static str {
        self.pick(
            "Re-capture the previously selected region on the same display layout",
            "Aynı ekran düzeninde son seçilen bölgeyi yeniden yakala",
        )
    }
    pub fn delayed_capture(&self) -> &'static str {
        self.pick("Delayed capture", "Gecikmeli çekim")
    }
    pub fn delay_seconds(&self, secs: u8) -> String {
        match self.lang {
            Lang::En => format!("Delay {secs} s"),
            Lang::Tr => format!("{secs} sn gecikmeli"),
        }
    }
    pub fn delay_repeat_seconds(&self, secs: u8) -> String {
        match self.lang {
            Lang::En => format!("Repeat last region ({secs} s)"),
            Lang::Tr => format!("Son bölgeyi tekrarla ({secs} sn)"),
        }
    }
    pub fn capture_options_tip(&self) -> &'static str {
        self.pick(
            "Repeat last region or delayed capture (3, 5, 10 s)",
            "Son bölgeyi tekrar yakala veya gecikmeli çekim (3, 5, 10 sn)",
        )
    }
    pub fn countdown_title(&self, secs: u8) -> String {
        match self.lang {
            Lang::En => format!("Capturing in {secs} s…"),
            Lang::Tr => format!("{secs} sn içinde yakalanıyor…"),
        }
    }
    pub fn countdown_cancel_hint(&self) -> &'static str {
        self.pick("Esc to cancel", "İptal için Esc")
    }
    pub fn no_last_region(&self) -> &'static str {
        self.pick(
            "No previous capture region yet. Select a region first.",
            "Henüz önceki bir yakalama bölgesi yok. Önce bir bölge seçin.",
        )
    }
    pub fn layout_changed_no_repeat(&self) -> &'static str {
        self.pick(
            "Display layout changed — previous region was not applied automatically.",
            "Monitör düzeni değişti — önceki bölge otomatik uygulanmadı.",
        )
    }
    pub fn lbl_repeat_hotkey(&self) -> &'static str {
        self.pick("Repeat last region shortcut", "Son bölgeyi tekrar yakalama kısayolu")
    }
    pub fn hotkey_clear(&self) -> &'static str {
        self.pick("Clear", "Temizle")
    }

    // ── Item 44: Album favorites, tags, date filter, multi-select & batch ops ──
    pub fn favorites_only(&self) -> &'static str {
        self.pick("Favorites", "Favoriler")
    }
    pub fn star_toggle_tip(&self, starred: bool) -> &'static str {
        if starred {
            self.pick("Remove from favorites", "Favorilerden çıkar")
        } else {
            self.pick("Add to favorites", "Favorilere ekle")
        }
    }
    pub fn date_all(&self) -> &'static str {
        self.pick("Any date", "Tüm tarihler")
    }
    pub fn date_today(&self) -> &'static str {
        self.pick("Today", "Bugün")
    }
    pub fn date_last_7(&self) -> &'static str {
        self.pick("Last 7 days", "Son 7 gün")
    }
    pub fn date_last_30(&self) -> &'static str {
        self.pick("Last 30 days", "Son 30 gün")
    }
    pub fn date_custom(&self) -> &'static str {
        self.pick("Custom range…", "Özel aralık…")
    }
    pub fn date_from_hint(&self) -> &'static str {
        self.pick("From YYYY-MM-DD", "Başlangıç YYYY-AA-GG")
    }
    pub fn date_to_hint(&self) -> &'static str {
        self.pick("To YYYY-MM-DD", "Bitiş YYYY-AA-GG")
    }
    pub fn date_invalid(&self) -> &'static str {
        self.pick("Invalid date range (use YYYY-MM-DD)", "Geçersiz tarih aralığı (YYYY-AA-GG)")
    }
    pub fn all_tags_label(&self) -> &'static str {
        self.pick("All tags", "Tüm etiketler")
    }
    pub fn tag_add_hint(&self) -> &'static str {
        self.pick("Add tags (comma-separated)…", "Etiket ekle (virgülle)…")
    }
    pub fn tag_add_btn(&self) -> &'static str {
        self.pick("Tag", "Etiketle")
    }
    pub fn clear_filters(&self) -> &'static str {
        self.pick("Reset filters", "Filtreleri sıfırla")
    }
    pub fn album_selected_count(&self, n: usize) -> String {
        match self.lang {
            Lang::En => format!("{n} selected"),
            Lang::Tr => format!("{n} seçili"),
        }
    }
    pub fn select_all_label(&self) -> &'static str {
        self.pick("Select all", "Tümünü seç")
    }
    pub fn clear_selection_label(&self) -> &'static str {
        self.pick("Clear", "Temizle")
    }
    pub fn batch_star(&self) -> &'static str {
        self.pick("Star", "Yıldızla")
    }
    pub fn batch_unstar(&self) -> &'static str {
        self.pick("Unstar", "Yıldızı kaldır")
    }
    pub fn batch_rename(&self) -> &'static str {
        self.pick("Rename…", "Yeniden adlandır…")
    }
    pub fn batch_move(&self) -> &'static str {
        self.pick("Move…", "Taşı…")
    }
    pub fn batch_delete(&self) -> &'static str {
        self.pick("Delete…", "Sil…")
    }
    pub fn batch_rename_title(&self, n: usize) -> String {
        match self.lang {
            Lang::En => format!("Batch rename ({n} items)"),
            Lang::Tr => format!("Toplu yeniden adlandırma ({n} öğe)"),
        }
    }
    pub fn batch_rename_pattern(&self) -> &'static str {
        self.pick("Pattern", "Şablon")
    }
    pub fn batch_rename_pattern_hint(&self) -> &'static str {
        self.pick(
            "Tokens: {name}, {n}, {n:02}, {n:03}, {date}",
            "Değişkenler: {name}, {n}, {n:02}, {n:03}, {date}",
        )
    }
    pub fn batch_rename_start(&self) -> &'static str {
        self.pick("Start #", "Başlangıç #")
    }
    pub fn batch_rename_find(&self) -> &'static str {
        self.pick("Find", "Bul")
    }
    pub fn batch_rename_replace(&self) -> &'static str {
        self.pick("Replace", "Değiştir")
    }
    pub fn batch_move_title(&self, n: usize) -> String {
        match self.lang {
            Lang::En => format!("Batch move ({n} items)"),
            Lang::Tr => format!("Toplu taşıma ({n} öğe)"),
        }
    }
    pub fn batch_move_dest(&self) -> &'static str {
        self.pick("Target folder", "Hedef klasör")
    }
    pub fn batch_move_browse(&self) -> &'static str {
        self.pick("Choose folder…", "Klasör seç…")
    }
    pub fn batch_move_skip_conflicts(&self) -> &'static str {
        self.pick("Skip conflicting files", "Çakışan dosyaları atla")
    }
    pub fn batch_delete_title(&self, n: usize) -> String {
        match self.lang {
            Lang::En => format!("Move {n} items to Recycle Bin?"),
            Lang::Tr => format!("{n} öğe Geri Dönüşüm Kutusu'na taşınsın mı?"),
        }
    }
    pub fn batch_col_source(&self) -> &'static str {
        self.pick("Current name", "Mevcut ad")
    }
    pub fn batch_col_target(&self) -> &'static str {
        self.pick("Target name", "Hedef ad")
    }
    pub fn batch_col_status(&self) -> &'static str {
        self.pick("Status", "Durum")
    }
    pub fn batch_status_ready(&self) -> &'static str {
        self.pick("Ready", "Hazır")
    }
    pub fn batch_status_unchanged(&self) -> &'static str {
        self.pick("Unchanged", "Değişmedi")
    }
    pub fn batch_status_same_folder(&self) -> &'static str {
        self.pick("Same folder", "Aynı klasör")
    }
    pub fn batch_status_conflict_exists(&self) -> &'static str {
        self.pick("Conflict: file exists", "Çakışma: dosya var")
    }
    pub fn batch_status_conflict_dup(&self) -> &'static str {
        self.pick("Conflict: duplicate name", "Çakışma: yinelenen ad")
    }
    pub fn batch_status_invalid(&self) -> &'static str {
        self.pick("Invalid name", "Geçersiz ad")
    }
    pub fn batch_summary(&self, ready: usize, conflicts: usize) -> String {
        match self.lang {
            Lang::En => format!("{ready} ready · {conflicts} conflicts"),
            Lang::Tr => format!("{ready} hazır · {conflicts} çakışma"),
        }
    }
    pub fn batch_resolve_conflicts_hint(&self) -> &'static str {
        self.pick(
            "Resolve all conflicts before applying changes.",
            "Uygulamadan önce tüm çakışmaları giderin.",
        )
    }
    pub fn batch_apply(&self) -> &'static str {
        self.pick("Apply", "Uygula")
    }
    pub fn batch_renamed_notice(&self, n: usize) -> String {
        match self.lang {
            Lang::En => format!("Renamed {n} files"),
            Lang::Tr => format!("{n} dosya yeniden adlandırıldı"),
        }
    }
    pub fn batch_moved_notice(&self, moved: usize, skipped: usize) -> String {
        match self.lang {
            Lang::En if skipped > 0 => format!("Moved {moved} files ({skipped} skipped)"),
            Lang::En => format!("Moved {moved} files"),
            Lang::Tr if skipped > 0 => format!("{moved} dosya taşındı ({skipped} atlandı)"),
            Lang::Tr => format!("{moved} dosya taşındı"),
        }
    }
    pub fn batch_deleted_notice(&self, n: usize) -> String {
        match self.lang {
            Lang::En => format!("Moved {n} files to Recycle Bin"),
            Lang::Tr => format!("{n} dosya Geri Dönüşüm Kutusu'na taşındı"),
        }
    }
    pub fn select_card_tip(&self) -> &'static str {
        self.pick("Select item (Ctrl/Shift for multi-select)", "Öğeyi seç (çoklu seçim için Ctrl/Shift)")
    }

    // ── Item 45: Scrolling / Long page capture ──
    pub fn scroll_capture(&self) -> &'static str {
        self.pick("Long page capture", "Uzun sayfa yakalama")
    }
    pub fn scroll_select_banner(&self) -> &'static str {
        self.pick(
            "Long capture: drag to select the scrollable area, then release to begin scrolling.",
            "Uzun sayfa yakalama: kaydırılacak alanı sürükleyip bırakın.",
        )
    }
    pub fn scroll_hud_status(&self, frames: usize, w: u32, h: u32, used_mb: f32, limit_mb: f32) -> String {
        match self.lang {
            Lang::En => format!("{frames} frames · {w}×{h} px · {used_mb:.0}/{limit_mb:.0} MB"),
            Lang::Tr => format!("{frames} kare · {w}×{h} px · {used_mb:.0}/{limit_mb:.0} MB"),
        }
    }
    pub fn scroll_hud_move(&self) -> &'static str {
        self.pick("Drag to move the window", "Pencereyi taşımak için sürükleyin")
    }
    pub fn scroll_hud_hint(&self) -> &'static str {
        self.pick(
            "Scroll manually — frames stitch automatically.",
            "Elle kaydırın — kareler otomatik birleştirilir.",
        )
    }
    pub fn scroll_auto_scrolling_hint(&self) -> &'static str {
        self.pick(
            "Move the mouse to pause scrolling. Esc cancels the capture.",
            "Duraklatmak için fareyi oynatın. Esc çekimi iptal eder.",
        )
    }
    pub fn scroll_auto_no_movement(&self) -> &'static str {
        self.pick(
            "No movement detected. Click the page and scroll manually.",
            "Sayfa kaymadı. Sayfaya tıklayıp elle kaydırın.",
        )
    }
    pub fn scroll_auto_start(&self) -> &'static str {
        self.pick("Auto-scroll", "Otomatik kaydır")
    }
    pub fn scroll_auto_pause(&self) -> &'static str {
        self.pick("Pause", "Duraklat")
    }
    pub fn scroll_add_frame(&self) -> &'static str {
        self.pick("+ Frame", "+ Kare")
    }
    pub fn scroll_finish(&self) -> &'static str {
        self.pick("Finish", "Bitir")
    }
    pub fn scroll_limit_memory(&self) -> &'static str {
        self.pick(
            "Memory limit reached. Select Finish to review and save.",
            "Bellek sınırına ulaşıldı. İncelemek ve kaydetmek için Bitir’e basın.",
        )
    }
    pub fn scroll_limit_output(&self) -> &'static str {
        self.pick(
            "Maximum stitched output size reached.",
            "Azami birleştirilmiş çıktı boyutuna ulaşıldı.",
        )
    }
    pub fn scroll_limit_frames(&self) -> &'static str {
        self.pick(
            "Maximum frame count reached.",
            "Azami kare sayısına ulaşıldı.",
        )
    }
    pub fn scroll_review_title(&self) -> &'static str {
        self.pick("Long Capture Review", "Uzun Sayfa Önizleme")
    }
    pub fn scroll_sticky_header(&self) -> &'static str {
        self.pick("Sticky header trim (px)", "Sabit üst çubuk kırpma (px)")
    }
    pub fn scroll_sticky_footer(&self) -> &'static str {
        self.pick("Sticky footer trim (px)", "Sabit alt çubuk kırpma (px)")
    }
    pub fn scroll_seam_section(&self) -> &'static str {
        self.pick("Seam & duplicate rows", "Ek yeri ve yinelenen satırlar")
    }
    pub fn scroll_seam_label(&self, index: usize, total: usize, confidence: f32) -> String {
        let pct = (confidence * 100.0).round() as u32;
        match self.lang {
            Lang::En => format!("Seam {index}/{total} (match {pct}%)"),
            Lang::Tr => format!("Ek yeri {index}/{total} (eşleşme %{pct})"),
        }
    }
    pub fn scroll_overlap_px(&self) -> &'static str {
        self.pick("Overlap trim (px)", "Örtüşme düzeltmesi (px)")
    }
    pub fn scroll_reset_auto(&self) -> &'static str {
        self.pick("Reset auto", "Otomatiğe dön")
    }
    pub fn scroll_drop_frame(&self, frame_num: usize) -> String {
        match self.lang {
            Lang::En => format!("Remove frame #{frame_num}"),
            Lang::Tr => format!("#{frame_num}. kareyi kaldır"),
        }
    }
    pub fn scroll_exceeds_album_limit(&self, parts: usize) -> String {
        match self.lang {
            Lang::En => format!(
                "This image exceeds the album/editor limit (40 MP or 16,384 px height). Save as {parts} split PNG files so every part opens cleanly in the album."
            ),
            Lang::Tr => format!(
                "Bu görüntü albüm/editör sınırını (40 MP veya 16.384 px yükseklik) aşıyor. Her parçanın albümde sorunsuz açılması için {parts} parça hâlinde kaydetmeniz önerilir."
            ),
        }
    }
    pub fn scroll_save_split(&self, parts: usize) -> String {
        match self.lang {
            Lang::En => format!("Save as {parts} split PNGs"),
            Lang::Tr => format!("Bölerek kaydet ({parts} parça)"),
        }
    }
    pub fn scroll_open_editor(&self) -> &'static str {
        self.pick("Open in Editor", "Editörde aç")
    }
    pub fn scroll_save_single(&self) -> &'static str {
        self.pick("Save PNG", "PNG kaydet")
    }
    pub fn scroll_saved_split_notice(&self, parts: usize) -> String {
        match self.lang {
            Lang::En => format!("Saved {parts} split PNG files to album"),
            Lang::Tr => format!("{parts} parça PNG albüme kaydedildi"),
        }
    }
    pub fn scroll_discard(&self) -> &'static str {
        self.pick("Discard", "Vazgeç")
    }
    pub fn scroll_low_confidence_hint(&self) -> &'static str {
        self.pick(
            "Low match confidence — check seam preview for duplicated or missing lines.",
            "Düşük eşleşme güveni — yinelenen veya eksik satırlar için ek yerini kontrol edin.",
        )
    }
    pub fn scroll_review_auto_ok(&self) -> &'static str {
        self.pick("Auto-stitched cleanly", "Otomatik birleştirildi")
    }
    pub fn scroll_review_needs_check(&self) -> &'static str {
        self.pick(
            "Some seams had low confidence — review below",
            "Bazı ek yerlerinde düşük güven — aşağıdan kontrol edin",
        )
    }
    pub fn scroll_adjust_toggle(&self) -> &'static str {
        self.pick(
            "Fine-tune seams & sticky bars",
            "Ek yerlerini ve sabit çubukları ayarla",
        )
    }
}
