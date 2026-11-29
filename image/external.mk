# BR2_EXTERNAL glue — see docs/development/building-the-image.md
include $(sort $(wildcard $(BR2_EXTERNAL_MESTROIMAGE_PATH)/package/*/*.mk))
