/* GPL-3.0-only. Linux x86-64 reviewed synthetic executable only.
 * No libc, interpreter, path lookup, network, writes to files or child
 * creation. Accept one argv element and an empty environment; report a
 * fixed readiness notification, then exit successfully only on stdin EOF.
 */
.section .rodata
ready:
    .ascii "{\"method\":\"pap/fixtureReady\",\"params\":{}}\n"
.set ready_len, . - ready

.section .text
.global _start
.type _start,@function
_start:
    cmpq $1, (%rsp)
    jne reject
    cmpq $0, 16(%rsp)
    jne reject
    cmpq $0, 24(%rsp)
    jne reject
    /* close_range(3, UINT_MAX, 0): only this fixture's own descriptors. */
    mov $436, %eax
    mov $3, %edi
    mov $-1, %esi
    xor %edx, %edx
    syscall
    test %rax, %rax
    jne reject
    /* write the one fixed readiness frame to stdout. */
    mov $1, %eax
    mov $1, %edi
    lea ready(%rip), %rsi
    mov $ready_len, %edx
    syscall
    cmp $ready_len, %rax
    jne reject
    /* Wait for EOF, never interpret or echo supplied bytes. */
    sub $8, %rsp
    xor %eax, %eax
    xor %edi, %edi
    mov %rsp, %rsi
    mov $1, %edx
    syscall
    test %rax, %rax
    jne reject
    xor %edi, %edi
    jmp finish
reject:
    mov $2, %edi
finish:
    mov $60, %eax
    syscall
.size _start, . - _start
.section .note.GNU-stack,"",@progbits
