import ctypes
import struct
import sys

RT_ICON = 3
RT_GROUP_ICON = 14
LANG_EN_US = 0x0409

kernel32 = ctypes.windll.kernel32
kernel32.BeginUpdateResourceW.argtypes = [ctypes.c_wchar_p, ctypes.c_bool]
kernel32.BeginUpdateResourceW.restype = ctypes.c_void_p
kernel32.UpdateResourceW.argtypes = [
    ctypes.c_void_p,
    ctypes.c_void_p,
    ctypes.c_void_p,
    ctypes.c_uint16,
    ctypes.c_void_p,
    ctypes.c_uint32,
]
kernel32.UpdateResourceW.restype = ctypes.c_bool
kernel32.EndUpdateResourceW.argtypes = [ctypes.c_void_p, ctypes.c_bool]
kernel32.EndUpdateResourceW.restype = ctypes.c_bool


def embed_ico(exe_path: str, ico_path: str) -> None:
    ico = open(ico_path, "rb").read()
    reserved, itype, count = struct.unpack_from("<HHH", ico, 0)
    assert reserved == 0 and itype == 1 and count > 0

    grp = bytearray(struct.pack("<HHH", 0, 1, count))
    icons = []
    for i in range(count):
        w, h, cc, res, planes, bpp, sz, off = struct.unpack_from("<BBBBHHII", ico, 6 + i * 16)
        img = ico[off : off + sz]
        icon_id = i + 1
        icons.append((icon_id, img))
        grp.extend(struct.pack("<BBBBHHIH", w, h, cc, res, planes, bpp, sz, icon_id))

    h_upd = kernel32.BeginUpdateResourceW(exe_path, False)
    if not h_upd:
        raise RuntimeError(f"BeginUpdateResourceW failed: {ctypes.GetLastError()}")

    for icon_id, img in icons:
        ok = kernel32.UpdateResourceW(
            h_upd, ctypes.c_void_p(RT_ICON), ctypes.c_void_p(icon_id), LANG_EN_US, img, len(img)
        )
        if not ok:
            raise RuntimeError(f"UpdateResourceW(RT_ICON) failed: {ctypes.GetLastError()}")

    grp_bytes = bytes(grp)
    ok = kernel32.UpdateResourceW(
        h_upd,
        ctypes.c_void_p(RT_GROUP_ICON),
        ctypes.c_void_p(1),
        LANG_EN_US,
        grp_bytes,
        len(grp_bytes),
    )
    if not ok:
        raise RuntimeError(f"UpdateResourceW(RT_GROUP_ICON) failed: {ctypes.GetLastError()}")

    if not kernel32.EndUpdateResourceW(h_upd, False):
        raise RuntimeError(f"EndUpdateResourceW failed: {ctypes.GetLastError()}")
    print(f"Successfully embedded {count} icon sizes into {exe_path}")


if __name__ == "__main__":
    embed_ico(sys.argv[1], sys.argv[2])
