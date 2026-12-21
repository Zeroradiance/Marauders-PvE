
/* WARNING: Function: __security_check_cookie replaced with injection: security_check_cookie */

void FUN_14093b080(longlong param_1,longlong *param_2,longlong *param_3)

{
  uint uVar1;
  longlong *plVar2;
  int *piVar3;
  longlong *plVar4;
  longlong *plVar5;
  int iVar6;
  undefined1 *puVar7;
  undefined1 *puVar8;
  ulonglong uVar9;
  ulonglong uVar10;
  longlong lVar11;
  longlong lVar12;
  int iVar13;
  undefined2 *puVar14;
  undefined1 auStack_368 [32];
  undefined ***local_348;
  undefined ***local_340;
  int local_338;
  int local_334;
  undefined2 *local_330;
  undefined8 local_328;
  longlong local_320;
  undefined8 local_318;
  longlong local_310;
  undefined8 local_308;
  longlong *local_300;
  longlong *local_2f8;
  undefined2 *local_2f0;
  undefined8 local_2e8;
  longlong local_2e0;
  longlong *local_2d8;
  longlong *local_2d0;
  undefined1 *local_2c8;
  undefined1 *local_2c0;
  longlong *local_2b8;
  longlong *local_2b0;
  longlong *local_2a8;
  longlong *local_2a0;
  undefined8 local_298;
  longlong *local_290;
  undefined8 local_288;
  undefined8 local_280;
  undefined **local_278;
  longlong local_270;
  undefined ***local_240;
  undefined **local_238 [7];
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
  undefined1 *local_108;
  undefined1 *local_100;
  int local_f8;
  undefined1 local_e8 [128];
  undefined1 *local_68;
  undefined1 *local_60;
  int local_58;
  ulonglong local_48;
  
  local_48 = DAT_1457d2080 ^ (ulonglong)auStack_368;
  puVar8 = (undefined1 *)0x0;
  local_330 = (undefined2 *)0x0;
  local_328 = 0;
  local_2e0 = param_1;
  local_2b8 = param_2;
  local_2b0 = param_3;
  FUN_1407f1030(&local_330,0xe);
  iVar13 = (int)local_328 + 0xe;
  local_328 = CONCAT44(local_328._4_4_,iVar13);
  if (local_328._4_4_ < iVar13) {
    FUN_1407f0b50(&local_330);
    iVar13 = (int)local_328;
  }
  local_348 = (undefined ***)CONCAT62(local_348._2_6_,0x3f);
  FUN_1408b7170(local_330,0xe,"SoloMatchmake");
  local_2f8 = (longlong *)FUN_1408ba8b0();
  local_300 = local_2f8 + 2;
  FUN_1407e6c40(&local_300,local_300,local_300);
  local_320 = 0;
  local_318 = 0;
  FUN_1407f1030(&local_320,0xb);
  iVar6 = (int)local_318 + 0xb;
  local_318 = CONCAT44(local_318._4_4_,iVar6);
  if (local_318._4_4_ < iVar6) {
    FUN_1407f0b50(&local_320);
  }
  FUN_14193be50(local_320,L"FleetAlias",0x16);
  FUN_141a73490(local_300,&local_320,param_3);
  if (local_320 != 0) {
    FUN_141962110();
  }
  local_310 = 0;
  local_308 = 0;
  FUN_1407f1030(&local_310,7);
  iVar6 = (int)local_308 + 7;
  local_308 = CONCAT44(local_308._4_4_,iVar6);
  if (local_308._4_4_ < iVar6) {
    FUN_1407f0b50(&local_310);
  }
  FUN_14193be50(local_310,L"region",0xe);
  FUN_141a73490(local_300,&local_310,param_2);
  if (local_310 != 0) {
    FUN_141962110();
  }
  plVar4 = local_2f8;
  plVar5 = local_300;
  if (local_2f8 != (longlong *)0x0) {
    *(int *)(local_2f8 + 1) = (int)local_2f8[1] + 1;
  }
  local_2f0 = (undefined2 *)0x0;
  local_2e8 = 0;
  FUN_1408d5a00(&local_298,&local_2f0,0);
  local_2a8 = plVar5;
  local_2a0 = plVar4;
  if (plVar4 != (longlong *)0x0) {
    *(int *)(plVar4 + 1) = (int)plVar4[1] + 1;
  }
  local_2d0 = (longlong *)FUN_1408ba550(&local_2a8);
  local_2d8 = local_2d0 + 2;
  FUN_1407e6c40(&local_2d8,local_2d8,local_2d8);
  FUN_1408baa40(&local_2d8,local_298,1);
  plVar5 = local_2d0;
  if (local_2d0 != (longlong *)0x0) {
    plVar2 = local_2d0 + 1;
    *(int *)plVar2 = (int)*plVar2 + -1;
    if ((int)*plVar2 == 0) {
      (**(code **)*local_2d0)(local_2d0);
      piVar3 = (int *)((longlong)plVar5 + 0xc);
      *piVar3 = *piVar3 + -1;
      if (*piVar3 == 0) {
        (**(code **)(*plVar5 + 8))(plVar5,1);
      }
    }
  }
  if (plVar4 != (longlong *)0x0) {
    plVar5 = plVar4 + 1;
    *(int *)plVar5 = (int)*plVar5 + -1;
    if ((int)*plVar5 == 0) {
      (**(code **)*plVar4)(plVar4);
      piVar3 = (int *)((longlong)plVar4 + 0xc);
      *piVar3 = *piVar3 + -1;
      if (*piVar3 == 0) {
        (**(code **)(*plVar4 + 8))(plVar4,1);
      }
    }
  }
  if (local_290 != (longlong *)0x0) {
    plVar5 = local_290 + 1;
    *(int *)plVar5 = (int)*plVar5 + -1;
    if ((int)*plVar5 == 0) {
      (**(code **)*local_290)(local_290);
      piVar3 = (int *)((longlong)local_290 + 0xc);
      *piVar3 = *piVar3 + -1;
      if (*piVar3 == 0) {
        (**(code **)(*local_290 + 8))(local_290,1);
      }
    }
  }
  if (plVar4 != (longlong *)0x0) {
    plVar5 = plVar4 + 1;
    *(int *)plVar5 = (int)*plVar5 + -1;
    if ((int)*plVar5 == 0) {
      (**(code **)*plVar4)(plVar4);
      piVar3 = (int *)((longlong)plVar4 + 0xc);
      *piVar3 = *piVar3 + -1;
      if (*piVar3 == 0) {
        (**(code **)(*plVar4 + 8))(plVar4,1);
      }
    }
  }
  lVar11 = -1;
  local_68 = (undefined1 *)0x0;
  if ((int)local_2e8 == 0) {
    puVar14 = &DAT_1440413c0;
LAB_14093b374:
    uVar10 = 0xffffffffffffffff;
    do {
      uVar9 = uVar10;
      uVar10 = uVar9 + 1;
    } while (puVar14[uVar10] != 0);
    local_338 = 0;
    FUN_1408b7a60(&local_338,(int)uVar10 * 4,puVar14,uVar10 & 0xffffffff);
    local_58 = local_338;
    uVar1 = local_338 + 1;
    puVar7 = puVar8;
    if ((0x80 < uVar1) && (uVar1 != 0)) {
      puVar7 = (undefined1 *)FUN_14196fb10(0,(longlong)(int)uVar1,0);
      local_68 = puVar7;
    }
    local_2c8 = local_e8;
    if (puVar7 != (undefined1 *)0x0) {
      local_2c8 = puVar7;
    }
    local_60 = local_2c8;
    FUN_1408b7300(&local_2c8,uVar1,puVar14,(int)uVar9 + 2);
  }
  else {
    puVar14 = local_2f0;
    if (local_2f0 != (undefined2 *)0x0) goto LAB_14093b374;
    local_58 = 0;
    local_60 = (undefined1 *)0x0;
  }
  local_1b0 = 0;
  uStack_1a8 = 0;
  lVar12 = -1;
  local_1a0 = 0;
  uStack_198 = 0;
  do {
    lVar12 = lVar12 + 1;
  } while (local_60[lVar12] != '\0');
  FUN_1408bcd20(&local_1b0);
  local_238[0] = &PTR_LAB_144092780;
  local_200 = local_238;
  plVar5 = *(longlong **)(local_2e0 + 0xfd0);
  local_278 = &PTR_LAB_144092750;
  local_240 = &local_278;
  local_1d8[0] = '\x01';
  local_1d0 = (uint)local_1b0;
  uStack_1cc = local_1b0._4_4_;
  uStack_1c8 = (undefined4)uStack_1a8;
  uStack_1c4 = uStack_1a8._4_4_;
  local_270 = local_2e0;
  local_1c0 = local_1a0;
  uStack_1b8 = uStack_198;
  local_108 = (undefined1 *)0x0;
  puVar14 = &DAT_1440413c0;
  if ((iVar13 == 0) || (puVar14 = local_330, local_330 != (undefined2 *)0x0)) {
    uVar10 = 0xffffffffffffffff;
    do {
      uVar9 = uVar10;
      uVar10 = uVar9 + 1;
    } while (puVar14[uVar10] != 0);
    local_334 = 0;
    FUN_1408b7a60(&local_334,(int)uVar10 * 4,puVar14,uVar10 & 0xffffffff);
    local_f8 = local_334;
    uVar1 = local_334 + 1;
    if ((0x80 < uVar1) && (uVar1 != 0)) {
      puVar8 = (undefined1 *)FUN_14196fb10(0,(longlong)(int)uVar1,0);
      local_108 = puVar8;
    }
    local_2c0 = local_188;
    if (puVar8 != (undefined1 *)0x0) {
      local_2c0 = puVar8;
    }
    local_100 = local_2c0;
    FUN_1408b7300(&local_2c0,uVar1,puVar14,(int)uVar9 + 2);
  }
  else {
    local_100 = (undefined1 *)0x0;
    local_f8 = 0;
  }
  lVar12 = local_2e0;
  local_1f8[0] = 0;
  local_1f8[1] = 0;
  local_1f8[2] = 0;
  local_1f8[3] = 0;
  do {
    lVar11 = lVar11 + 1;
  } while (local_100[lVar11] != '\0');
  FUN_1408bcd20(local_1f8,local_100,lVar11);
  if (*(longlong *)(lVar12 + 0xfe8) != 0) {
    LOCK();
    piVar3 = (int *)(*(longlong *)(lVar12 + 0xfe8) + 8);
    *piVar3 = *piVar3 + 1;
    UNLOCK();
  }
  local_288 = *(undefined8 *)(lVar12 + 0xfe0);
  local_340 = local_238;
  local_348 = &local_278;
  local_280 = *(undefined8 *)(lVar12 + 0xfe8);
  (**(code **)(*plVar5 + 0x240))(plVar5,&local_288,local_1f8,local_1d8);
  if (0xf < local_1f8[3]) {
    uVar9 = local_1f8[3] + 1;
    uVar10 = local_1f8[0];
    if (0xfff < uVar9) {
      uVar10 = *(ulonglong *)(local_1f8[0] - 8);
      uVar9 = local_1f8[3] + 0x28;
      if (0x1f < (local_1f8[0] - uVar10) - 8) goto LAB_14093b69b;
    }
    thunk_FUN_141962110(uVar10,uVar9);
  }
  local_1f8[0] = local_1f8[0] & 0xffffffffffffff00;
  local_1f8[2] = 0;
  local_1f8[3] = 0xf;
  if (local_108 != (undefined1 *)0x0) {
    FUN_141962110();
  }
  if (local_1d8[0] != '\0') {
    if (0xf < uStack_1b8) {
      lVar12 = CONCAT44(uStack_1cc,local_1d0);
      uVar10 = uStack_1b8 + 1;
      lVar11 = lVar12;
      if (0xfff < uVar10) {
        lVar11 = *(longlong *)(lVar12 + -8);
        uVar10 = uStack_1b8 + 0x28;
        if (0x1f < (lVar12 - lVar11) - 8U) {
LAB_14093b69b:
                    /* WARNING: Subroutine does not return */
          _invalid_parameter_noinfo_noreturn();
        }
      }
      thunk_FUN_141962110(lVar11,uVar10);
    }
    local_1c0 = 0;
    uStack_1b8 = 0xf;
    local_1d0 = local_1d0 & 0xffffff00;
  }
  if (local_68 != (undefined1 *)0x0) {
    FUN_141962110();
  }
  if (local_2f0 != (undefined2 *)0x0) {
    FUN_141962110();
  }
  plVar5 = local_2f8;
  if (local_2f8 != (longlong *)0x0) {
    plVar4 = local_2f8 + 1;
    *(int *)plVar4 = (int)*plVar4 + -1;
    if ((int)*plVar4 == 0) {
      (**(code **)*local_2f8)(local_2f8);
      piVar3 = (int *)((longlong)plVar5 + 0xc);
      *piVar3 = *piVar3 + -1;
      if (*piVar3 == 0) {
        (**(code **)(*plVar5 + 8))(plVar5,1);
      }
    }
  }
  if (local_330 != (undefined2 *)0x0) {
    FUN_141962110(local_330);
  }
  if (*local_2b8 != 0) {
    FUN_141962110();
  }
  if (*local_2b0 != 0) {
    FUN_141962110();
  }
  return;
}


