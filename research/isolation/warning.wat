(module
  (memory (export "memory") 1)
  ;; Host writes a UTF-8 paragraph at byte 0. Only "! " marks a warning.
  (func (export "style") (param $len i32) (result i32)
    (if (result i32) (i32.ge_u (local.get $len) (i32.const 2))
      (then (i32.eq (i32.load16_u (i32.const 0)) (i32.const 0x2021)))
      (else (i32.const 0)))))
