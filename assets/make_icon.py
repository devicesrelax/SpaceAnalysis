import os
import struct
import zlib


def make_png(size: int) -> bytes:
    """Render a crisp anti-aliased Treemap app icon as RGBA PNG."""
    pixels = bytearray(size * size * 4)

    def blend_pixel(x: int, y: int, r: int, g: int, b: int, a: int):
        if x < 0 or y < 0 or x >= size or y >= size or a <= 0:
            return
        idx = (y * size + x) * 4
        if a == 255:
            pixels[idx : idx + 4] = bytes((r, g, b, 255))
        else:
            inv = 255 - a
            pixels[idx] = (pixels[idx] * inv + r * a) // 255
            pixels[idx + 1] = (pixels[idx + 1] * inv + g * a) // 255
            pixels[idx + 2] = (pixels[idx + 2] * inv + b * a) // 255
            pixels[idx + 3] = min(255, pixels[idx + 3] + a)

    def fill_rounded_rect(x0, y0, x1, y1, rad, color):
        r, g, b, a = color
        for y in range(max(0, int(y0)), min(size, int(y1) + 1)):
            for x in range(max(0, int(x0)), min(size, int(x1) + 1)):
                dx = max(x0 + rad - x, 0.0, x - (x1 - rad))
                dy = max(y0 + rad - y, 0.0, y - (y1 - rad))
                dist = (dx * dx + dy * dy) ** 0.5
                if dist <= rad - 0.5:
                    blend_pixel(x, y, r, g, b, a)
                elif dist < rad + 0.5:
                    cov = int(a * (rad + 0.5 - dist))
                    blend_pixel(x, y, r, g, b, max(0, min(255, cov)))

    pad = size * 0.06
    rad = size * 0.18
    # Outer border (accent blue)
    fill_rounded_rect(pad, pad, size - pad - 1, size - pad - 1, rad, (59, 130, 246, 255))
    # Inner dark slate background
    bp = max(1.5, size * 0.04)
    fill_rounded_rect(
        pad + bp, pad + bp, size - pad - bp - 1, size - pad - bp - 1, rad * 0.78, (18, 22, 33, 255)
    )

    # Treemap blocks inside
    m = pad + bp + size * 0.08
    iw = size - 2 * m
    gap = max(1.5, size * 0.04)
    r_blk = max(1.0, size * 0.05)

    # Left big block (Blue)
    lw = iw * 0.52 - gap * 0.5
    fill_rounded_rect(m, m, m + lw, m + iw, r_blk, (59, 130, 246, 255))

    # Right top block (Green)
    rx = m + lw + gap
    rw = iw - lw - gap
    th = iw * 0.54 - gap * 0.5
    fill_rounded_rect(rx, m, rx + rw, m + th, r_blk, (52, 184, 128, 255))

    # Right bottom-left (Amber)
    by = m + th + gap
    bh = iw - th - gap
    bw1 = rw * 0.52 - gap * 0.5
    fill_rounded_rect(rx, by, rx + bw1, by + bh, r_blk, (234, 158, 52, 255))

    # Right bottom-right (Coral)
    fill_rounded_rect(rx + bw1 + gap, by, rx + rw, by + bh, r_blk, (225, 85, 105, 255))

    # Encode RGBA PNG
    raw = bytearray()
    stride = size * 4
    for y in range(size):
        raw.append(0)
        raw.extend(pixels[y * stride : (y + 1) * stride])

    def chunk(tag: bytes, data: bytes) -> bytes:
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    idat = zlib.compress(bytes(raw), 9)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")


def build_ico(pngs: list[tuple[int, bytes]]) -> bytes:
    header = struct.pack("<HHH", 0, 1, len(pngs))
    entries = bytearray()
    offset = 6 + 16 * len(pngs)
    for sz, data in pngs:
        w = 0 if sz >= 256 else sz
        entries.extend(struct.pack("<BBBBHHII", w, w, 0, 0, 1, 32, len(data), offset))
        offset += len(data)
    return header + bytes(entries) + b"".join(d for _, d in pngs)


def build_coff_rsrc_obj(pngs: list[tuple[int, bytes]]) -> bytes:
    """Build a 64-bit COFF object file containing a .rsrc section with RT_GROUP_ICON and RT_ICON."""
    # Group icon directory payload (NEWHEADER + RESDIR entries)
    grp_data = bytearray(struct.pack("<HHH", 0, 1, len(pngs)))
    for idx, (sz, data) in enumerate(pngs, start=1):
        w = 0 if sz >= 256 else sz
        grp_data.extend(struct.pack("<BBBBHHIH", w, w, 0, 0, 1, 32, len(data), idx))

    # Resource tree structure:
    # Root dir (2 entries: type 3 RT_ICON, type 14 RT_GROUP_ICON)
    # Type 3 dir (N entries: IDs 1..N)
    # Type 14 dir (1 entry: ID 1)
    # Lang dirs (N + 1 dirs, each 1 entry: lang 0x0409)
    # Data entries (N + 1 IMAGE_RESOURCE_DATA_ENTRY)
    # Raw payloads (aligned to 4 bytes)

    n = len(pngs)
    num_data = n + 1

    def dir_hdr(num_id: int) -> bytes:
        return struct.pack("<IIHHHH", 0, 0, 0, 0, 0, num_id)

    def dir_entry(eid: int, offset: int, is_subdir: bool) -> bytes:
        if is_subdir:
            offset |= 0x80000000
        return struct.pack("<II", eid, offset)

    root_off = 0
    root_sz = 16 + 2 * 8

    type3_off = root_off + root_sz
    type3_sz = 16 + n * 8

    type14_off = type3_off + type3_sz
    type14_sz = 16 + 1 * 8

    lang_off = type14_off + type14_sz
    lang_sz_each = 16 + 8

    data_entries_off = lang_off + num_data * lang_sz_each
    payload_off = data_entries_off + num_data * 16

    rsrc = bytearray()
    # Root dir
    rsrc.extend(dir_hdr(2))
    rsrc.extend(dir_entry(3, type3_off, True))
    rsrc.extend(dir_entry(14, type14_off, True))

    # Type 3 (RT_ICON)
    rsrc.extend(dir_hdr(n))
    for i in range(n):
        rsrc.extend(dir_entry(i + 1, lang_off + i * lang_sz_each, True))

    # Type 14 (RT_GROUP_ICON)
    rsrc.extend(dir_hdr(1))
    rsrc.extend(dir_entry(1, lang_off + n * lang_sz_each, True))

    # Lang dirs
    for i in range(num_data):
        rsrc.extend(dir_hdr(1))
        rsrc.extend(dir_entry(0x0409, data_entries_off + i * 16, False))

    # Payloads + Data entries + Relocations
    payloads = bytearray()
    relocs = bytearray()
    all_blobs = [d for _, d in pngs] + [bytes(grp_data)]

    for i, blob in enumerate(all_blobs):
        cur_p_off = payload_off + len(payloads)
        # IMAGE_RESOURCE_DATA_ENTRY: OffsetToData (relocated), Size, CodePage, Reserved
        entry_off = len(rsrc)
        rsrc.extend(struct.pack("<IIII", cur_p_off, len(blob), 0, 0))
        # COFF Relocation: VirtualAddress, SymbolTableIndex (0 = .rsrc), Type (3 = IMAGE_REL_AMD64_ADDR32NB)
        relocs.extend(struct.pack("<IIH", entry_off, 0, 3))

        payloads.extend(blob)
        while len(payloads) % 4 != 0:
            payloads.append(0)

    rsrc.extend(payloads)

    # COFF File Header (20 bytes) + 1 Section Header (40 bytes)
    sym_table_off = 20 + 40 + len(rsrc) + len(relocs)
    coff_hdr = struct.pack("<HHIIIHH", 0x8664, 1, 0, sym_table_off, 1, 0, 0)
    sec_hdr = struct.pack(
        "<8sIIIIIIHHI",
        b".rsrc\x00\x00\x00",
        0,
        0,
        len(rsrc),
        20 + 40,
        20 + 40 + len(rsrc),
        0,
        num_data,
        0,
        0x40000040,  # IMAGE_SCN_CNT_INITIALIZED_DATA | IMAGE_SCN_MEM_READ
    )
    # 1 Symbol for ".rsrc" section (18 bytes) + 4-byte empty string table
    sym = struct.pack("<8sIhBB", b".rsrc\x00\x00\x00", 0, 1, 0, 3) + struct.pack("<B", 0)
    strtab = struct.pack("<I", 4)

    return coff_hdr + sec_hdr + bytes(rsrc) + bytes(relocs) + sym + strtab


if __name__ == "__main__":
    os.makedirs("assets", exist_ok=True)
    sizes = [16, 32, 48, 256]
    pngs = [(s, make_png(s)) for s in sizes]
    with open("assets/app.ico", "wb") as f:
        f.write(build_ico(pngs))
    with open("assets/icon_res.o", "wb") as f:
        f.write(build_coff_rsrc_obj(pngs))
    print("Generated assets/app.ico and assets/icon_res.o")
