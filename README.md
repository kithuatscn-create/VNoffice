<p align="center">
  <img alt="Vwrite" src="assets/app-icon/hicolor/128x128/apps/ai.storyteller.wordcraft.png" width="96">
</p>

<h1 align="center">Vwrite</h1>

<p align="center"><b>Trình soạn thảo văn bản miễn phí, mã nguồn mở, giao diện tiếng Việt.</b><br>
A free, open-source word processor with a Vietnamese interface.</p>

## Tải về (Download)

Vào mục **Releases** của kho này và tải `Vwrite-windows-x64-portable.zip`. Giải nén rồi chạy
`Vwrite.exe` — không cần cài đặt.

Bản dựng chưa được ký số, nên Windows SmartScreen có thể cảnh báo lần đầu chạy: chọn
**Thông tin thêm › Vẫn chạy** (More info › Run anyway).

## Về dự án

Vwrite là phiên bản sửa đổi của [WordCraft](https://github.com/storytold/wordcraft) của ArtCraft
Team và các cộng tác viên (MIT OR Apache-2.0). Thay đổi so với bản gốc:

- Đổi tên và biểu tượng ứng dụng thành Vwrite; gỡ bỏ thương hiệu ArtCraft theo giấy phép thương
  hiệu của dự án gốc.
- Giao diện chỉ có tiếng Việt (mặc định tiếng Việt bất kể ngôn ngữ hệ thống); bổ sung bản dịch
  còn thiếu trong `i18n/vi/`.
- Trang **Tệp › In** bố cục giống Microsoft Word: nút In lớn cạnh ô Số bản, mục Máy in, các thẻ
  Cài đặt, liên kết Thiết lập Trang, xem trước có điều hướng trang và thu phóng.
- Thanh công cụ (ribbon), thanh tiêu đề và thanh trạng thái sắp xếp theo Microsoft Word 365 (biểu tượng
  riêng của ứng dụng, không dùng hình ảnh của Microsoft).
- Phông chữ mặc định Times New Roman cỡ 14 (phông của Windows; nơi không có thì dùng Liberation Serif đi kèm,
  cùng kích thước chữ, giấy phép OFL).
- Ô **Phông** trên thẻ Trang chủ giống Word: danh sách phẳng, mỗi tên phông vẽ bằng chính phông đó, các mục
  Phông Chủ đề / Phông Đã dùng Gần đây / Tất cả Phông; gõ để lọc, Enter để áp dụng. Thư viện chọn phông
  (`craft-font-manager` của craft-libs, MIT OR Apache-2.0) được đưa vào `vendor/craft-font-manager` để sửa.
- Bản dựng Windows x64 portable tự động bằng GitHub Actions (`.github/workflows/build-windows.yml`).

Vwrite is not an ArtCraft product and is not endorsed by the ArtCraft Team.

## Build

Rust (stable, edition 2024). The interface catalogs and language data come from
[storytold/craft-i18n](https://github.com/storytold/craft-i18n) at the commit in `craft-i18n.rev`;
the build workflow checks it out, keeps only the Vietnamese catalogs, overlays `i18n/vi/`, and sets
`CRAFT_I18N_DIR`:

```
python tools/vwrite_i18n.py <craft-i18n checkout>
CRAFT_I18N_DIR=<craft-i18n checkout> cargo build --release -p wordcraft
```

## License

MIT OR Apache-2.0, as WordCraft ([`LICENSE-MIT`](LICENSE-MIT), [`LICENSE-APACHE`](LICENSE-APACHE)).
See [`NOTICE`](NOTICE) and [`ATTRIBUTION.md`](ATTRIBUTION.md).
