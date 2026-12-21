
/* WARNING: Function: __security_check_cookie replaced with injection: security_check_cookie */

void FUN_14093a1d0(longlong param_1,longlong *param_2,longlong *param_3,undefined8 *param_4,
                  undefined8 *param_5)

{
  int *piVar1;
  longlong *plVar2;
  longlong lVar3;
  undefined2 *puVar4;
  ulonglong uVar5;
  ulonglong uVar6;
  longlong lVar7;
  undefined2 *puVar8;
  longlong lVar9;
  undefined1 auStack_2b8 [32];
  undefined ***local_298;
  undefined ***local_290;
  undefined8 local_288;
  undefined8 local_280;
  undefined **local_278;
  longlong local_270;
  undefined ***local_240;
  undefined **local_238;
  longlong local_230;
  undefined ***local_200;
  ulonglong local_1f8 [4];
  char local_1d8 [8];
  uint local_1d0;
  undefined4 uStack_1cc;
  undefined4 uStack_1c8;
  undefined4 uStack_1c4;
  undefined8 local_1c0;
  ulonglong uStack_1b8;
  undefined8 local_1b0;
  undefined8 uStack_1a8;
  undefined8 local_1a0;
  ulonglong uStack_198;
  undefined1 local_188 [128];
  longlong local_108;
  undefined1 local_e8 [128];
  longlong local_68;
  ulonglong local_48;
  
  local_48 = DAT_1457d2080 ^ (ulonglong)auStack_2b8;
  *(undefined8 *)(param_1 + 0x1270) = *param_4;
  *(undefined8 *)(param_1 + 0x1278) = param_4[1];
  *(undefined8 *)(param_1 + 0x1280) = *param_5;
  *(undefined8 *)(param_1 + 0x1288) = param_5[1];
  if ((int)param_2[1] < 2) {
    lVar3 = *param_2;
  }
  else {
    puVar8 = &DAT_1440413c0;
    if ((int)param_3[1] == 0) {
      puVar4 = &DAT_1440413c0;
    }
    else {
      puVar4 = (undefined2 *)*param_3;
    }
    lVar3 = FUN_1408bd7c0(local_e8,puVar4);
    lVar7 = -1;
    local_1b0 = 0;
    uStack_1a8 = 0;
    lVar9 = -1;
    local_1a0 = 0;
    uStack_198 = 0;
    do {
      lVar9 = lVar9 + 1;
    } while (*(char *)(*(longlong *)(lVar3 + 0x88) + lVar9) != '\0');
    FUN_1408bcd20(&local_1b0);
    plVar2 = *(longlong **)(param_1 + 0xfd0);
    local_278 = &PTR_LAB_144092240;
    local_240 = &local_278;
    local_238 = &PTR_LAB_144092210;
    local_200 = &local_238;
    local_1d8[0] = '\x01';
    local_1d0 = (uint)local_1b0;
    uStack_1cc = local_1b0._4_4_;
    uStack_1c8 = (undefined4)uStack_1a8;
    uStack_1c4 = uStack_1a8._4_4_;
    local_1c0 = local_1a0;
    uStack_1b8 = uStack_198;
    if ((int)param_2[1] != 0) {
      puVar8 = (undefined2 *)*param_2;
    }
    local_270 = param_1;
    local_230 = param_1;
    lVar3 = FUN_1408bd7c0(local_188,puVar8);
    local_1f8[0] = 0;
    local_1f8[1] = 0;
    local_1f8[2] = 0;
    local_1f8[3] = 0;
    do {
      lVar7 = lVar7 + 1;
    } while (*(char *)(*(longlong *)(lVar3 + 0x88) + lVar7) != '\0');
    FUN_1408bcd20(local_1f8,*(longlong *)(lVar3 + 0x88),lVar7);
    if (*(longlong *)(param_1 + 0xfe8) != 0) {
      LOCK();
      piVar1 = (int *)(*(longlong *)(param_1 + 0xfe8) + 8);
      *piVar1 = *piVar1 + 1;
      UNLOCK();
    }
    local_288 = *(undefined8 *)(param_1 + 0xfe0);
    local_290 = &local_278;
    local_298 = &local_238;
    local_280 = *(undefined8 *)(param_1 + 0xfe8);
    (**(code **)(*plVar2 + 0x240))(plVar2,&local_288,local_1f8,local_1d8);
    if (0xf < local_1f8[3]) {
      uVar5 = local_1f8[3] + 1;
      uVar6 = local_1f8[0];
      if (0xfff < uVar5) {
        uVar6 = *(ulonglong *)(local_1f8[0] - 8);
        uVar5 = local_1f8[3] + 0x28;
        if (0x1f < (local_1f8[0] - uVar6) - 8) goto LAB_14093a43f;
      }
      thunk_FUN_141962110(uVar6,uVar5);
    }
    local_1f8[0] = local_1f8[0] & 0xffffffffffffff00;
    local_1f8[2] = 0;
    local_1f8[3] = 0xf;
    if (local_108 != 0) {
      FUN_141962110();
    }
    if (local_1d8[0] != '\0') {
      if (0xf < uStack_1b8) {
        lVar7 = CONCAT44(uStack_1cc,local_1d0);
        uVar6 = uStack_1b8 + 1;
        lVar3 = lVar7;
        if (0xfff < uVar6) {
          lVar3 = *(longlong *)(lVar7 + -8);
          uVar6 = uStack_1b8 + 0x28;
          if (0x1f < (lVar7 - lVar3) - 8U) {
LAB_14093a43f:
                    /* WARNING: Subroutine does not return */
            _invalid_parameter_noinfo_noreturn();
          }
        }
        thunk_FUN_141962110(lVar3,uVar6);
      }
      local_1c0 = 0;
      uStack_1b8 = 0xf;
      local_1d0 = local_1d0 & 0xffffff00;
    }
    if (local_68 != 0) {
      FUN_141962110();
    }
    lVar3 = *param_2;
  }
  if (lVar3 != 0) {
    FUN_141962110();
  }
  if (*param_3 != 0) {
    FUN_141962110();
  }
  return;
}


