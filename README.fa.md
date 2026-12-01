# Focus Lock — نسخهٔ Tauri v2 (Rust + WebView2)

بازسازی **Focus Lock** بر پایهٔ **Tauri v2** (بک‌اند بومی Rust + رابط سبک HTML/CSS/JS بدون نیاز به `node_modules`) تا هم همهٔ امکانات نسخهٔ اصلی را داشته باشد و هم برای توسعهٔ قابلیت‌های آینده (مثل System Tray، اجرای خودکار با ویندوز و افزونهٔ کروم) کاملاً آماده باشد.

## ساخت فایل اجرایی

```powershell
.\Build-Exe.bat
```

خروجی در مسیر `dist\FocusLock.exe` ساخته می‌شود.

## اجرای خط فرمان

هر دو سبک پارامترهای نسخهٔ قبلی (`-Work` و `--work`) پشتیبانی می‌شوند:

```powershell
.\dist\FocusLock.exe --work 45 --break 10 --long-break 25 --cycles 3 --start
```
