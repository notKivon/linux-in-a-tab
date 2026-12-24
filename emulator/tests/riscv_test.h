// Lets the official riscv-tests run in supervisor mode with no machine mode.
#ifndef RISCV_TEST_H
#define RISCV_TEST_H
#define RVTEST_RV64U
#define RVTEST_RV64UF
#define RVTEST_RV64UM
#define TESTNUM gp
#define RVTEST_CODE_BEGIN                                                      \
  .section .text.init; .globl _start;                                          \
  _start: li gp, 0; la t0, trapped; csrw stvec, t0;                            \
  li t0, 0x6000; csrs sstatus, t0; csrw fcsr, zero; j begin;                   \
  .align 2;                                                                    \
  trapped: li s1, 9999; j stop;                                                \
  stop: li a7, 0x53525354; li a6, 0; li a0, 0; li a1, 0; ecall; j stop;        \
  begin:
#define RVTEST_CODE_END
#define RVTEST_PASS li s1, 0; j stop;
#define RVTEST_FAIL mv s1, gp; bnez s1, 1f; li s1, 9998; 1: j stop;
#define EXTRA_DATA
#define RVTEST_DATA_BEGIN EXTRA_DATA .align 4; .global begin_signature; begin_signature:
#define RVTEST_DATA_END .align 4; .global end_signature; end_signature:
#endif
