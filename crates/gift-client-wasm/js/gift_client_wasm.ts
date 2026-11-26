// crates/gift-client-wasm/js/gift_client_wasm.ts — Zero-dependency Wasm ABI wrapper (<50 LOC)
export interface GiftWasmAbi extends WebAssembly.Exports {
  memory: WebAssembly.Memory;
  gift_scratch_ptr(): number;
  gift_scratch_cap(): number;
  gift_schema_fp(outPtr: number, outCap: number): number;
  gift_validate_payload(ptr: number, len: number): number;
  gift_stale_view_begin(entityPtr: number, entityLen: number, expectedVer: bigint): number;
  gift_stale_view_token(outPtr: number, outCap: number): number;
  gift_stale_view_resolve(httpStatus: number, serverVer: bigint): number;
}
const enc = new TextEncoder(), dec = new TextDecoder("utf-8", { fatal: true });
export class GiftWasmClient {
  private constructor(private readonly abi: GiftWasmAbi, public readonly schemaFp: string) {}
  static async init(wasmBytes: BufferSource): Promise<GiftWasmClient> {
    const abi = (await WebAssembly.instantiate(wasmBytes, {})).instance.exports as GiftWasmAbi;
    const ptr = abi.gift_scratch_ptr(), n = abi.gift_schema_fp(ptr, abi.gift_scratch_cap());
    if (n < 0) throw new Error(`gift_schema_fp failed: ${n}`);
    return new GiftWasmClient(abi, dec.decode(new Uint8Array(abi.memory.buffer, ptr, n)));
  }
  private writeScratch(data: Uint8Array): [number, number] {
    const ptr = this.abi.gift_scratch_ptr(), cap = this.abi.gift_scratch_cap();
    if (data.byteLength > cap) throw new RangeError(`Wasm scratch overflow: ${data.byteLength} > ${cap}`);
    new Uint8Array(this.abi.memory.buffer, ptr, data.byteLength).set(data);
    return [ptr, data.byteLength];
  }
  validate(payload: string | Uint8Array): number {
    const [ptr, len] = this.writeScratch(typeof payload === "string" ? enc.encode(payload) : payload);
    return this.abi.gift_validate_payload(ptr, len);
  }
  issueIdempotencyKey(entityId: string, expectedVer: bigint): string {
    const [ptr, len] = this.writeScratch(enc.encode(entityId));
    const rc = this.abi.gift_stale_view_begin(ptr, len, expectedVer);
    if (rc < 0) throw new Error(`gift_stale_view_begin failed: ${rc}`);
    const n = this.abi.gift_stale_view_token(ptr, this.abi.gift_scratch_cap());
    if (n < 0) throw new Error(`gift_stale_view_token failed: ${n}`);
    return dec.decode(new Uint8Array(this.abi.memory.buffer, ptr, n));
  }
  async submit(url: string, entityId: string, expectedVer: bigint, payload: string, init: RequestInit = {}) {
    const code = this.validate(payload);
    if (code !== 0) throw new Error(`Shared validation rejected payload: ${code}`);
    const headers = new Headers(init.headers);
    headers.set("X-Gift-Schema-FP", this.schemaFp);
    headers.set("Idempotency-Key", this.issueIdempotencyKey(entityId, expectedVer));
    const response = await fetch(url, { method: "POST", ...init, headers, body: payload });
    const serverVer = BigInt(response.headers.get("X-Gift-Server-Version") ?? expectedVer);
    return { ok: response.ok, status: response.status, state: this.abi.gift_stale_view_resolve(response.status, serverVer), response };
  }
}
