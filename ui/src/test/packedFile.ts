/** A file as `openlogs-cli export-raid-rooms` writes it, not zipped. */
export function packedFile(header: object, data: Uint8Array): ArrayBuffer {
  const json = new TextEncoder().encode(JSON.stringify(header));
  const headerLength = Math.ceil(json.length / 4) * 4;
  const bytes = new Uint8Array(4 + headerLength + data.length).fill(0x20);
  new DataView(bytes.buffer).setUint32(0, headerLength, true);
  bytes.set(json, 4);
  bytes.set(data, 4 + headerLength);
  return bytes.buffer;
}
