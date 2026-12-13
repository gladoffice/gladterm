(module
  (memory (export "memory") 1 1)
  (func (export "scan") (param $size i32) (result i32)
    (local $i i32) (local $sum i32)
    (block $done (loop $next
      (br_if $done (i32.gt_u (i32.add (local.get $i) (i32.const 8)) (local.get $size)))
      ;; Little-endian "https://". This prefix has no self-overlap.
      (if (i64.eq (i64.load align=1 (local.get $i)) (i64.const 0x2f2f3a7370747468))
        (then (local.set $sum (i32.add (local.get $sum) (i32.add (local.get $i) (i32.const 1))))))
      (local.set $i (i32.add (local.get $i) (i32.const 1)))
      (br $next)))
    (local.get $sum)))
