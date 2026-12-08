# SpaceAnalysis

Phần mềm phân tích dung lượng ổ cứng tốc độ cao trên Windows, kết hợp trực quan hóa **Squarified Treemap** (kiểu *SpaceSniffer*) và bộ công cụ phân tích chuyên sâu (kiểu *TreeSize*), đóng gói thành **1 file `.exe` portable (~4.4 MB)** không cần cài đặt.

## Tính năng chính

- **Quét ổ đĩa đa luồng tốc độ cao:** Dùng `rayon` quét song song, tự động bỏ qua NTFS junctions / reparse points để tránh đếm trùng và lặp vô hạn, hỗ trợ hủy giữa chừng.
- **Squarified Treemap tương tác:** Vẽ khối tỷ lệ lồng nhau theo cấp thư mục (`Depth 1..5`), tô màu theo loại tệp hoặc độ sâu, lọc tức thì (`*.mp4; >50MB`), hover xem chi tiết, click đồng bộ cây thư mục, double-click zoom vào thư mục.
- **Cây thư mục (TreeSize-style):** Sắp xếp theo dung lượng giảm dần, hiển thị thanh phần trăm dung lượng ngay trên từng dòng, chuột phải để mở Explorer, Copy Path hoặc chuyển vào Recycle Bin an toàn.
- **File Types & Top 100 Largest Files:** Thống kê dung lượng theo nhóm định dạng, Top 30 đuôi tệp và Top 100 tệp lớn nhất.
- **Duplicate File Finder:** Tìm tệp trùng lặp song song 3 tầng (Kích thước → 4KB prefix SHA-256 → Full SHA-256) và xóa bản sao vào Recycle Bin.
- **Old & Temp Files:** Tìm tệp cũ theo số ngày hoặc tệp tạm/log/cache để dọn dẹp.
- **Snapshots & Diff:** Lưu ảnh chụp lần quét (`.json`) và so sánh mức tăng/giảm dung lượng theo thời gian.
- **Export Báo cáo:** Xuất cây thư mục/báo cáo ra **CSV** hoặc **HTML**.
- **Tùy chỉnh giao diện, font chữ & màu sắc:** 4 bộ theme chuẩn tương phản (`Midnight Dark`, `Clean Light`, `High Contrast`, `Nordic Slate`), chọn font Windows (`Segoe UI`, `Tahoma`, `Arial`, `Consolas`), cỡ chữ, và bảng chọn màu từng thành phần.

## Cấu trúc dự án

```text
SpaceAnalysis/
├── .cargo/config.toml      # Cấu hình linker static cho Windows
├── assets/
│   ├── app.ico             # Icon ứng dụng (16, 32, 48, 256px)
│   ├── make_icon.py        # Script tạo icon
│   └── embed_ico.py        # Nhúng icon vào .exe qua Win32 UpdateResourceW
├── src/
│   ├── main.rs             # Giao diện egui/eframe & điều phối ứng dụng
│   ├── model.rs            # Cấu trúc cây ScanTree, FileNode, bộ lọc
│   ├── scanner.rs          # Bộ quét thư mục đa luồng (rayon)
│   ├── treemap.rs          # Thuật toán Squarified Treemap & render
│   ├── analytics.rs        # Thống kê, Duplicate Finder, Old/Temp, Snapshot, Export
│   ├── theme.rs            # Hệ thống theme, tương phản tự động & font Windows
│   ├── icons.rs            # Bộ icon vector vẽ bằng egui::Painter
│   └── win_utils.rs        # Win32 API: liệt kê ổ đĩa, Explorer, Recycle Bin
├── build.ps1               # Script build ra SpaceAnalysis.exe độc lập
├── Cargo.toml
└── LICENSE
```

## Hướng dẫn Build từ mã nguồn (Windows)

### Yêu cầu
- **Rust** (`rustup` với target `x86_64-pc-windows-gnullvm` và toolchain `stable-x86_64-pc-windows-gnu`)
- **Python 3** (để chạy script nhúng icon `assets/embed_ico.py`)

### Build 1 lệnh
```powershell
.\build.ps1
```
Kết quả đầu ra là `SpaceAnalysis.exe` ở thư mục gốc — chỉ liên kết các DLL hệ thống có sẵn trên Windows (`kernel32.dll`, `user32.dll`, `gdi32.dll`, `opengl32.dll`, `shell32.dll`, `msvcrt.dll`...), có thể copy sang máy Windows khác chạy ngay.
