// SPDX-License-Identifier: GPL-2.0+
/*
 * Copyright (c) 2024 inMusic Brands, Ltd.
 */

#include <string.h>
#include <tee.h>

#include "imb_optee_client.h"

#define STORAGE_UUID \
		{ 0x1b484ea5, 0x698b, 0x4142, \
			{ 0x82, 0xb8, 0x3a, 0xcf, 0x16, 0xe9, 0x9e, 0x2a } }

#define STORAGE_CMD_UBOOT_END		2

#define STORAGE_UUID_OTP \
                { 0x2d26d8a8, 0x5134, 0x4dd8, \
                        { 0xb3, 0x2f, 0xb3, 0x4b, 0xce, 0xeb, 0xc4, 0x71 } }

#define STORAGE_CMD_UBOOT_END_OTP	2
#define STORAGE_CMD_READ_ENABLE_FLAG	5

static int rk_storage_end_access(struct udevice *tee)
{
	const struct tee_optee_ta_uuid uuid = STORAGE_UUID;
	struct tee_open_session_arg open_session_arg;
	struct tee_invoke_arg invoke_arg;
	int ret;

	memset(&open_session_arg, 0, sizeof(open_session_arg));
	tee_optee_ta_uuid_to_octets(open_session_arg.uuid, &uuid);
	ret = tee_open_session(tee, &open_session_arg, 0, NULL);
	if (ret)
		return ret;

	memset(&invoke_arg, 0, sizeof(invoke_arg));
	invoke_arg.func = STORAGE_CMD_UBOOT_END;
	invoke_arg.session = open_session_arg.session;

	ret = tee_invoke_func(tee, &invoke_arg, 0, NULL);
	if (ret)
		goto close_session;

	ret = invoke_arg.ret;

close_session:
	tee_close_session(tee, open_session_arg.session);
	return ret;
}

static bool rk_storage_otp_is_enabled(struct udevice *tee, u32 session)
{
	struct tee_shm *shm_enable;
	struct tee_invoke_arg arg;
	struct tee_param param;
	u32 enable;
	int ret;

	ret = tee_shm_alloc(tee, sizeof(enable), TEE_SHM_ALLOC, &shm_enable);
	if (ret)
		return true;	// If anything fails, assume it's enabled!

	memset(&param, 0, sizeof(param));
	param.attr = TEE_PARAM_ATTR_TYPE_MEMREF_OUTPUT;
	param.u.memref.shm = shm_enable;
	param.u.memref.size = sizeof(enable);

	memset(&arg, 0, sizeof(arg));
	arg.func = STORAGE_CMD_READ_ENABLE_FLAG;
	arg.session = session;

	ret = tee_invoke_func(tee, &arg, 1, &param);
	if (ret)
		goto shm_free;

	ret = arg.ret;
	if (ret)
		goto shm_free;

	memcpy(&enable, shm_enable->addr, sizeof(enable));

	if (enable)
		ret = 1;

shm_free:
	tee_shm_free(shm_enable);
	return ret != 0;
}

static int rk_storage_otp_end_access(struct udevice *tee)
{
	const struct tee_optee_ta_uuid uuid = STORAGE_UUID_OTP;
	struct tee_open_session_arg open_session_arg;
	struct tee_invoke_arg invoke_arg;
	int ret;

	memset(&open_session_arg, 0, sizeof(open_session_arg));
	tee_optee_ta_uuid_to_octets(open_session_arg.uuid, &uuid);
	ret = tee_open_session(tee, &open_session_arg, 0, NULL);
	if (ret)
		return ret;

	if (!rk_storage_otp_is_enabled(tee, open_session_arg.session))
		goto close_session;

	memset(&invoke_arg, 0, sizeof(invoke_arg));
	invoke_arg.func = STORAGE_CMD_UBOOT_END_OTP;
	invoke_arg.session = open_session_arg.session;

	ret = tee_invoke_func(tee, &invoke_arg, 0, NULL);
	if (ret)
		goto close_session;

	ret = invoke_arg.ret;

close_session:
	tee_close_session(tee, open_session_arg.session);
	return ret;
}

void imb_optee_end_access(void)
{
	struct udevice *tee;
	int ret;

	tee = tee_find_device(NULL, NULL, NULL, NULL);
	if (!tee) {
		pr_warn("failed to find TEE device\n");
		return;
	}

	ret = rk_storage_end_access(tee);
	if (ret)
		pr_err("failed to end storage data access: %d\n", ret);

	ret = rk_storage_otp_end_access(tee);
	if (ret)
		pr_err("failed to end OTP storage access: %d\n", ret);
}
