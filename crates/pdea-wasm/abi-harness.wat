;; Drives the phase-A exports through the real module's memory.
;; `wasmtime run --preload pdea=pdea.wasm abi-harness.wat`
(module
  (import "pdea" "memory" (memory 1))
  (import "pdea" "pdea_abi_version" (func $version (result i32)))
  (import "pdea" "pdea_text_cap" (func $cap (result i32)))
  (import "pdea" "pdea_record_len" (func $rlen (result i32)))
  (import "pdea" "pdea_scratch_len" (func $slen (result i32)))
  (import "pdea" "pdea_scratch" (func $scratch (result i32)))
  (import "pdea" "pdea_from_decimal" (func $from_dec (param i32) (result i32)))
  (import "pdea" "pdea_from_ratio" (func $from_ratio (result i32)))
  (import "pdea" "pdea_add" (func $add (result i32)))
  (import "pdea" "pdea_to_string" (func $to_str (result i32)))
  (import "pdea" "pdea_from_binary64" (func $from_f64 (result i32)))
  (import "pdea" "pdea_to_binary64" (func $to_f64 (result i32)))
  (import "pdea" "pdea_profile" (func $profile (result i32)))

  (func $fill (param $at i32) (param $n i32) (param $byte i32)
    (local $i i32)
    (block $done
      (loop $loop
        (br_if $done (i32.ge_u (local.get $i) (local.get $n)))
        (i32.store8 (i32.add (local.get $at) (local.get $i)) (local.get $byte))
        (local.set $i (i32.add (local.get $i) (i32.const 1)))
        (br $loop))))

  (func $copy (param $dst i32) (param $src i32) (param $n i32)
    (local $i i32)
    (block $done
      (loop $loop
        (br_if $done (i32.ge_u (local.get $i) (local.get $n)))
        (i32.store8
          (i32.add (local.get $dst) (local.get $i))
          (i32.load8_u (i32.add (local.get $src) (local.get $i))))
        (local.set $i (i32.add (local.get $i) (i32.const 1)))
        (br $loop))))

  (func (export "_start")
    (local $base i32)
    (local $out i32)
    (local $a i32)
    (local $b i32)
    (local $exp i32)
    (local $payload i32)
    (if (i32.ne (call $version) (i32.const 2)) (then unreachable))
    (if (i32.ne (call $cap) (i32.const 256)) (then unreachable))
    (if (i32.ne (call $rlen) (i32.const 40)) (then unreachable))
    (if (i32.ne (call $slen) (i32.const 376)) (then unreachable))
    (local.set $base (call $scratch))
    (local.set $a (i32.add (local.get $base) (i32.const 256)))
    (local.set $b (i32.add (local.get $base) (i32.const 296)))
    (local.set $out (i32.add (local.get $base) (i32.const 336)))

    ;; Profile descriptor. Exponent width is 8 or 12; the fields have to add up.
    (local.set $exp (call $profile))
    (if (i32.and (i32.ne (local.get $exp) (i32.const 8)) (i32.ne (local.get $exp) (i32.const 12))) (then unreachable))
    (if (i32.ne (i32.load (local.get $out)) (i32.const 128)) (then unreachable))
    (if (i32.ne (i32.load (i32.add (local.get $out) (i32.const 4))) (local.get $exp)) (then unreachable))
    (if (i32.ne (i32.load (i32.add (local.get $out) (i32.const 8))) (i32.const 7)) (then unreachable))
    (local.set $payload (i32.load (i32.add (local.get $out) (i32.const 12))))
    (if (i32.ne (i32.add (i32.add (local.get $payload) (local.get $exp)) (i32.const 15)) (i32.const 128)) (then unreachable))

    ;; "0.1" -> (1, 5, -1)
    (i32.store8 (local.get $base) (i32.const 0x30))
    (i32.store8 (i32.add (local.get $base) (i32.const 1)) (i32.const 0x2e))
    (i32.store8 (i32.add (local.get $base) (i32.const 2)) (i32.const 0x31))
    (if (i32.ne (call $from_dec (i32.const 3)) (i32.const 0)) (then unreachable))
    (if (i32.ne (i32.load8_u (local.get $out)) (i32.const 1)) (then unreachable))
    (if (i32.ne (i32.load8_u (i32.add (local.get $out) (i32.const 16))) (i32.const 5)) (then unreachable))
    (if (i32.ne (i32.load (i32.add (local.get $out) (i32.const 32))) (i32.const -1)) (then unreachable))
    (if (i32.ne (i32.load (i32.add (local.get $out) (i32.const 36))) (i32.const 0)) (then unreachable))
    (call $copy (local.get $a) (local.get $out) (i32.const 40))

    ;; "0.2" then add the saved 0.1. Sum is 0.3 = (3, 5, -1).
    (i32.store8 (i32.add (local.get $base) (i32.const 2)) (i32.const 0x32))
    (if (i32.ne (call $from_dec (i32.const 3)) (i32.const 0)) (then unreachable))
    (call $copy (local.get $b) (local.get $out) (i32.const 40))
    (if (i32.ne (call $add) (i32.const 0)) (then unreachable))
    (if (i32.ne (i32.load8_u (local.get $out)) (i32.const 3)) (then unreachable))
    (if (i32.ne (i32.load8_u (i32.add (local.get $out) (i32.const 16))) (i32.const 5)) (then unreachable))
    (if (i32.ne (i32.load (i32.add (local.get $out) (i32.const 32))) (i32.const -1)) (then unreachable))

    ;; to_string of that sum is "0.3"
    (call $copy (local.get $a) (local.get $out) (i32.const 40))
    (if (i32.ne (call $to_str) (i32.const 3)) (then unreachable))
    (if (i32.ne (i32.load8_u (local.get $base)) (i32.const 0x30)) (then unreachable))
    (if (i32.ne (i32.load8_u (i32.add (local.get $base) (i32.const 1))) (i32.const 0x2e)) (then unreachable))
    (if (i32.ne (i32.load8_u (i32.add (local.get $base) (i32.const 2))) (i32.const 0x33)) (then unreachable))

    ;; denominator 0 is division by zero, and OUT is not a record.
    (call $fill (local.get $a) (i32.const 40) (i32.const 0))
    (i32.store8 (local.get $a) (i32.const 1))
    (if (i32.ne (call $from_ratio) (i32.const 1)) (then unreachable))
    (if (i32.ne (i32.load8_u (local.get $out)) (i32.const 255)) (then unreachable))

    ;; binary64 1.0 round-trips through the record.
    (call $fill (local.get $a) (i32.const 40) (i32.const 0))
    (i32.store (i32.add (local.get $a) (i32.const 4)) (i32.const 0x3ff00000))
    (if (i32.ne (call $from_f64) (i32.const 0)) (then unreachable))
    (if (i32.ne (i32.load8_u (local.get $out)) (i32.const 1)) (then unreachable))
    (if (i32.ne (i32.load8_u (i32.add (local.get $out) (i32.const 16))) (i32.const 1)) (then unreachable))
    (if (i32.ne (i32.load (i32.add (local.get $out) (i32.const 32))) (i32.const 0)) (then unreachable))
    (call $copy (local.get $a) (local.get $out) (i32.const 40))
    (if (i32.ne (call $to_f64) (i32.const 0)) (then unreachable))
    (if (i32.ne (i32.load (local.get $out)) (i32.const 0)) (then unreachable))
    (if (i32.ne (i32.load (i32.add (local.get $out) (i32.const 4))) (i32.const 0x3ff00000)) (then unreachable)))
)
