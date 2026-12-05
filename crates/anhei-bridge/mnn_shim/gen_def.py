"""从 MNN.dll 导出表生成 MNN.def（供 lib.exe 生成导入库）。

用法：python gen_def.py <MNN.dll> <out.def>
只依赖标准库。
"""

import struct
import sys


def build_def(dll_path: str) -> str:
    data = open(dll_path, "rb").read()
    if data[:2] != b"MZ":
        raise SystemExit("不是 PE 文件")
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe : pe + 4] != b"PE\0\0":
        raise SystemExit("不是 PE 文件")
    coff = pe + 4
    sections_count = struct.unpack_from("<H", data, coff + 2)[0]
    optional_size = struct.unpack_from("<H", data, coff + 16)[0]
    optional = coff + 20
    magic = struct.unpack_from("<H", data, optional)[0]
    is64 = magic == 0x20B
    data_directory = optional + (112 if is64 else 96)
    export_rva, _ = struct.unpack_from("<II", data, data_directory)

    sections = []
    table = optional + optional_size
    for index in range(sections_count):
        entry = table + index * 40
        virtual_size, virtual_address, raw_size, raw_address = struct.unpack_from(
            "<IIII", data, entry + 8
        )
        sections.append((virtual_address, max(virtual_size, raw_size), raw_address))

    def offset_of(rva: int) -> int:
        for virtual_address, size, raw_address in sections:
            if virtual_address <= rva < virtual_address + size:
                return raw_address + (rva - virtual_address)
        raise SystemExit(f"RVA 0x{rva:x} 不在任何节内")

    export_offset = offset_of(export_rva)
    _, name_count, _, names_rva, _ = struct.unpack_from("<IIIII", data, export_offset + 20)
    names_offset = offset_of(names_rva)
    lines = ["LIBRARY MNN", "EXPORTS"]
    for index in range(name_count):
        name_rva = struct.unpack_from("<I", data, names_offset + index * 4)[0]
        name_offset = offset_of(name_rva)
        end = data.index(b"\0", name_offset)
        lines.append("  " + data[name_offset:end].decode("utf-8", "replace"))
    return "\r\n".join(lines) + "\r\n"


def main() -> None:
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    text = build_def(sys.argv[1])
    with open(sys.argv[2], "w", encoding="utf-8", newline="") as handle:
        handle.write(text)
    print(f"wrote {sys.argv[2]} ({text.count(chr(10)) - 2} exports)")


if __name__ == "__main__":
    main()
