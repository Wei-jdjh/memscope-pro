# memscope-pro

<p align="center">
  <img src="MemScope Pro.png" width="128" alt="Wei的網路小工具圖示">
</p>

記憶體資訊檢測工具（Memory information & diagnostic tool）。

## 下載與使用 (Download)

目前最新版本：`v0.0.2`

一般 Windows 使用者免安裝環境，請前往 [Releases 頁面](https://github.com/Wei-jdjh/memscope-pro/releases/latest) 下載最新的 `.zip` 壓縮檔（例如 `memscope_pro-v0.0.2-windows.zip`）。

下載完成後，請**先解壓縮**，再雙擊資料夾內的 `memscope_pro.exe` 即可直接執行。

*(首次開啟若出現 Windows SmartScreen 警告，請點選「其他資訊」→「仍要執行」。)*

## 功能特色 (Features)

1. 即時顯示記憶體概況。
2. 提供記憶體健康檢測。
3. 顯示所有正在進行的處理程序。

## 如何建置與執行 (Build & Run)

1. 下載此儲存庫：
   ```bash
   git clone https://github.com/Wei-jdjh/memscope-pro.git
   cd memscope-pro
   ```

2. 開發模式執行：
   ```bash
   cargo run
   ```

3. 編譯最佳化執行檔（Release）：
   ```bash
   cargo build --release
   ```
   編譯完成的 `.exe` 執行檔位於 `target/release/memscope_pro.exe`。

## 授權條款 (License)

本專案採用 [MIT License](LICENSE) 授權。
