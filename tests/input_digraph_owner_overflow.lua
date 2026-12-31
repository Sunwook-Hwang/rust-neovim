-- Isolated existing overflow failure; keep out of the normal contract process.
jit.off()
vim.fn.execute('digraphs xz 99999999999999999999')
