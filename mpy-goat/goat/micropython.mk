GOAT_MOD_DIR := $(USERMOD_DIR)
SRC_USERMOD_C += $(GOAT_MOD_DIR)/modgoat.c
CFLAGS_USERMOD += -I$(GOAT_MOD_DIR) -Wno-error=unused-but-set-global
