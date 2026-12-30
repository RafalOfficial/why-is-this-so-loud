# check-exe.py file.exe   fails unless Windows' own folder is the only place this exe loads its parts from (see build.rs)
import struct, sys

b = open(sys.argv[1], 'rb').read()
pe = struct.unpack_from('<I', b, 0x3C)[0]
sections, optional = struct.unpack_from('<H', b, pe + 6)[0], struct.unpack_from('<H', b, pe + 20)[0]
load_config = struct.unpack_from('<I', b, pe + 24 + 112 + 10 * 8)[0]
flags = None
for i in range(sections):
    size, start, stored, at = struct.unpack_from('<IIII', b, pe + 24 + optional + 40 * i + 8)
    if start <= load_config < start + max(size, stored):
        flags = struct.unpack_from('<H', b, at + load_config - start + 78)[0]
if flags != 0x800:
    sys.exit(f'{sys.argv[1]}: the flag is {flags}, it has to be 0x800')
print(f'{sys.argv[1]}: loads parts only from System32, {len(b) / 1e6:.1f} MB')
