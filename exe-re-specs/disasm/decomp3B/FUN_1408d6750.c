
/* WARNING: Function: __security_check_cookie replaced with injection: security_check_cookie */

void FUN_1408d6750(undefined8 param_1,longlong *param_2,longlong *param_3)

{
  int *piVar1;
  void **ppvVar2;
  void *pvVar3;
  void *pvVar4;
  int iVar5;
  longlong *plVar6;
  longlong *plVar7;
  int iVar8;
  longlong lVar9;
  int iVar10;
  undefined1 auStack_3c8 [32];
  undefined2 local_3a8;
  longlong *local_398;
  undefined8 uStack_390;
  longlong **local_388;
  void **local_380;
  void *local_378;
  undefined8 local_370;
  void *local_368;
  undefined8 local_360;
  void *local_358;
  undefined8 local_350;
  undefined1 local_348 [8];
  void *local_340;
  ulonglong local_338;
  void *local_330;
  ulonglong local_328;
  void *local_320;
  ulonglong local_318;
  longlong *local_308;
  longlong *plStack_300;
  longlong *local_2f8;
  longlong *plStack_2f0;
  longlong *local_2e8;
  longlong *plStack_2e0;
  longlong *local_2d8;
  longlong *plStack_2d0;
  longlong *local_2c8;
  longlong *plStack_2c0;
  undefined8 local_2b8;
  longlong *local_2b0;
  void *local_2a8;
  int local_2a0;
  undefined4 local_29c;
  undefined8 local_298;
  undefined8 local_290;
  undefined8 local_278;
  undefined8 local_270;
  undefined8 uStack_268;
  undefined8 local_258;
  undefined4 local_250;
  undefined1 local_248;
  undefined1 local_247;
  undefined1 local_246;
  void *local_240;
  int local_238;
  undefined4 local_234;
  void *local_230;
  int local_228;
  undefined4 local_224;
  undefined8 local_220;
  undefined8 local_218;
  undefined8 local_200;
  undefined8 local_1f8;
  undefined8 uStack_1f0;
  undefined8 local_1e0;
  undefined4 local_1d8;
  undefined8 local_1d0;
  undefined8 local_1c8;
  undefined8 local_1b0;
  undefined8 local_1a8;
  undefined8 uStack_1a0;
  undefined8 local_190;
  undefined4 local_188;
  longlong *local_178;
  int local_170;
  int local_16c;
  longlong local_168 [4];
  longlong local_148;
  undefined4 local_140;
  undefined4 local_13c;
  undefined4 local_138;
  undefined4 local_134;
  longlong local_128;
  undefined4 local_120;
  undefined1 local_118;
  undefined1 local_117;
  undefined1 local_116;
  longlong *local_110;
  undefined8 local_108;
  void *local_100;
  ulonglong local_f8;
  longlong local_f0 [4];
  longlong local_d0;
  undefined8 local_c8;
  undefined8 uStack_c0;
  longlong local_b0;
  undefined4 local_a8;
  longlong local_a0 [4];
  longlong local_80;
  undefined8 local_78;
  undefined8 uStack_70;
  longlong local_60;
  undefined4 local_58;
  ulonglong local_48;
  
  local_48 = DAT_1457d2080 ^ (ulonglong)auStack_3c8;
  plVar7 = (longlong *)0x0;
  local_178 = (longlong *)0x0;
  local_168[0] = 0;
  local_168[1] = 0;
  local_148 = 0;
  local_140 = 0;
  local_13c = 0x80;
  local_138 = 0xffffffff;
  local_134 = 0;
  local_128 = 0;
  local_120 = 0;
  local_110 = (longlong *)0x0;
  local_108 = 0;
  local_100 = (void *)0x0;
  local_f8 = 0;
  local_f0[0] = 0;
  local_f0[1] = 0;
  local_d0 = 0;
  local_c8 = 0x8000000000;
  uStack_c0 = 0xffffffff;
  local_b0 = 0;
  local_a8 = 0;
  local_a0[0] = 0;
  local_a0[1] = 0;
  local_80 = 0;
  local_78 = 0x8000000000;
  uStack_70 = 0xffffffff;
  local_60 = 0;
  local_58 = 0;
  local_398 = (longlong *)0x0;
  uStack_390 = (longlong *)0x0;
  FUN_1407f1030(&local_398,0xc);
  uStack_390._0_4_ = (int)uStack_390 + 0xc;
  if (uStack_390._4_4_ < (int)uStack_390) {
    FUN_1407f0b50(&local_398);
  }
  iVar10 = uStack_390._4_4_;
  iVar5 = (int)uStack_390;
  plVar6 = local_398;
  local_3a8 = 0x3f;
  FUN_1408b7170(local_398,0xc,"Leaderboard");
  if (local_178 != (longlong *)0x0) {
    FUN_141962110();
  }
  local_178 = plVar6;
  local_170 = iVar5;
  local_16c = iVar10;
  plVar6 = (longlong *)FUN_140db38c0(0x50);
  local_2e8 = plVar7;
  if (plVar6 != (longlong *)0x0) {
    plVar6[2] = 0;
    plVar6[3] = 0;
    plVar6[7] = 0;
    plVar6[9] = 0;
    *plVar6 = 0;
    plVar6[1] = 0;
    plVar6[4] = 0;
    *(undefined4 *)(plVar6 + 5) = 0;
    *(undefined4 *)((longlong)plVar6 + 0x2c) = 0x80;
    *(undefined4 *)(plVar6 + 6) = 0xffffffff;
    *(undefined4 *)((longlong)plVar6 + 0x34) = 0;
    plVar6[8] = 0;
    local_2e8 = plVar6;
  }
  plVar6 = (longlong *)FUN_140db38c0(0x18);
  if (plVar6 != (longlong *)0x0) {
    *(undefined4 *)(plVar6 + 1) = 1;
    *(undefined4 *)((longlong)plVar6 + 0xc) = 1;
    *plVar6 = (longlong)&PTR_FUN_14408f610;
    plVar6[2] = (longlong)local_2e8;
    plVar7 = plVar6;
  }
  plStack_2e0 = plVar7;
  FUN_1407e6c40(&local_2e8,local_2e8,local_2e8);
  local_398 = (longlong *)0x0;
  uStack_390 = (longlong *)0x0;
  FUN_1407f1030(&local_398,2);
  iVar5 = (int)uStack_390 + 2;
  uStack_390 = (longlong *)CONCAT44(uStack_390._4_4_,iVar5);
  if (uStack_390._4_4_ < iVar5) {
    FUN_1407f0b50(&local_398);
  }
  local_3a8 = 0x3f;
  FUN_1408b7170(local_398,2,&DAT_14408ee10);
  FUN_141a73490(local_2e8,&local_398,param_2);
  if (local_398 != (longlong *)0x0) {
    FUN_141962110();
  }
  local_320 = (void *)0x0;
  local_318 = 0;
  FUN_1408d5a00(&local_2b8,&local_320,0);
  plVar7 = plStack_2e0;
  local_2c8 = local_2e8;
  plStack_2c0 = plStack_2e0;
  if (plStack_2e0 != (longlong *)0x0) {
    *(int *)(plStack_2e0 + 1) = (int)plStack_2e0[1] + 1;
  }
  local_380 = (void **)FUN_1408ba550(&local_2c8);
  local_388 = local_380 + 2;
  FUN_1407e6c40(&local_388,local_388,local_388);
  FUN_1408bb650(&local_388,local_2b8,1);
  ppvVar2 = local_380;
  if (local_380 != (void **)0x0) {
    plVar6 = (longlong *)(local_380 + 1);
    *(int *)plVar6 = (int)*plVar6 + -1;
    if ((int)*plVar6 == 0) {
      (**(code **)*local_380)();
      piVar1 = (int *)((longlong)ppvVar2 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (**(code **)((longlong)*ppvVar2 + 8))(ppvVar2,1);
      }
    }
  }
  if (plVar7 != (longlong *)0x0) {
    plVar6 = plVar7 + 1;
    *(int *)plVar6 = (int)*plVar6 + -1;
    if ((int)*plVar6 == 0) {
      (**(code **)*plVar7)();
      piVar1 = (int *)((longlong)plVar7 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (**(code **)(*plVar7 + 8))(plVar7,1);
      }
    }
  }
  pvVar4 = local_320;
  iVar5 = (int)local_318;
  local_358 = (void *)0x0;
  local_350 = 0;
  if (((int)local_318 != 0) && (iVar10 = (int)local_318 + -1, iVar10 != 0)) {
    if (iVar10 < 1) {
      memmove((void *)0x0,local_320,(size_t)((longlong)iVar10 * 2));
      *(undefined2 *)((longlong)iVar10 * 2) = 0;
      iVar8 = ((int)local_350 - iVar5) + iVar10;
      if (iVar8 != 0) {
        memmove((void *)((longlong)local_358 + (longlong)iVar5 * 2),
                (void *)((longlong)local_358 + 2),(longlong)iVar8 * 2);
      }
      local_350 = CONCAT44(local_350._4_4_,(int)local_350 + iVar10);
      FUN_1407f0c60(&local_358);
    }
    else {
      FUN_1407f1030(&local_358,local_318 & 0xffffffff);
      iVar5 = (int)local_350 + 1 + iVar10;
      local_350 = CONCAT44(local_350._4_4_,iVar5);
      if (local_350._4_4_ < iVar5) {
        FUN_1407f0b50(&local_358);
      }
      pvVar3 = local_358;
      memcpy(local_358,pvVar4,(longlong)iVar10 * 2);
      *(undefined2 *)((longlong)iVar10 * 2 + (longlong)pvVar3) = 0;
    }
  }
  plVar7 = (longlong *)0x0;
  local_398 = (longlong *)0x0;
  uStack_390 = (longlong *)0x0;
  FUN_1407f1030(&local_398,0xb);
  iVar5 = (int)uStack_390 + 0xb;
  uStack_390 = (longlong *)CONCAT44(uStack_390._4_4_,iVar5);
  if (uStack_390._4_4_ < iVar5) {
    FUN_1407f0b50(&local_398);
  }
  local_3a8 = 0x3f;
  FUN_1408b7170(local_398,0xb,"playername");
  local_388 = &local_398;
  local_380 = &local_358;
  FUN_1408b96d0(local_168,local_348,&local_388,0);
  if (local_398 != (longlong *)0x0) {
    FUN_141962110();
  }
  plVar6 = (longlong *)FUN_140db38c0(0x50);
  local_2f8 = plVar7;
  if (plVar6 != (longlong *)0x0) {
    plVar6[2] = 0;
    plVar6[3] = 0;
    plVar6[7] = 0;
    plVar6[9] = 0;
    *plVar6 = 0;
    plVar6[1] = 0;
    plVar6[4] = 0;
    *(undefined4 *)(plVar6 + 5) = 0;
    *(undefined4 *)((longlong)plVar6 + 0x2c) = 0x80;
    *(undefined4 *)(plVar6 + 6) = 0xffffffff;
    *(undefined4 *)((longlong)plVar6 + 0x34) = 0;
    plVar6[8] = 0;
    local_2f8 = plVar6;
  }
  plVar6 = (longlong *)FUN_140db38c0(0x18);
  if (plVar6 != (longlong *)0x0) {
    *(undefined4 *)(plVar6 + 1) = 1;
    *plVar6 = (longlong)&PTR_FUN_14408f610;
    *(undefined4 *)((longlong)plVar6 + 0xc) = 1;
    plVar6[2] = (longlong)local_2f8;
    plVar7 = plVar6;
  }
  plStack_2f0 = plVar7;
  FUN_1407e6c40(&local_2f8,local_2f8,local_2f8);
  local_398 = (longlong *)0x0;
  uStack_390 = (longlong *)0x0;
  FUN_1407f1030(&local_398,2);
  iVar5 = (int)uStack_390 + 2;
  uStack_390 = (longlong *)CONCAT44(uStack_390._4_4_,iVar5);
  if (uStack_390._4_4_ < iVar5) {
    FUN_1407f0b50(&local_398);
  }
  local_3a8 = 0x3f;
  FUN_1408b7170(local_398,2,&DAT_14408ee64);
  local_388 = (longlong **)0x0;
  local_380 = (void **)0x0;
  FUN_141915410(&local_388,0);
  FUN_141a73490(local_2f8,&local_398,&local_388);
  if (local_388 != (longlong **)0x0) {
    FUN_141962110();
  }
  if (local_398 != (longlong *)0x0) {
    FUN_141962110();
  }
  local_330 = (void *)0x0;
  local_328 = 0;
  FUN_1408d5a00(&local_2c8,&local_330,0);
  plVar7 = plStack_2f0;
  local_2d8 = local_2f8;
  plStack_2d0 = plStack_2f0;
  if (plStack_2f0 != (longlong *)0x0) {
    *(int *)(plStack_2f0 + 1) = (int)plStack_2f0[1] + 1;
  }
  local_380 = (void **)FUN_1408ba550(&local_2d8);
  local_388 = local_380 + 2;
  FUN_1407e6c40(&local_388,local_388,local_388);
  FUN_1408bb650(&local_388,local_2c8,1);
  ppvVar2 = local_380;
  if (local_380 != (void **)0x0) {
    plVar6 = (longlong *)(local_380 + 1);
    *(int *)plVar6 = (int)*plVar6 + -1;
    if ((int)*plVar6 == 0) {
      (**(code **)*local_380)();
      piVar1 = (int *)((longlong)ppvVar2 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (**(code **)((longlong)*ppvVar2 + 8))(ppvVar2,1);
      }
    }
  }
  if (plVar7 != (longlong *)0x0) {
    plVar6 = plVar7 + 1;
    *(int *)plVar6 = (int)*plVar6 + -1;
    if ((int)*plVar6 == 0) {
      (**(code **)*plVar7)();
      piVar1 = (int *)((longlong)plVar7 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (**(code **)(*plVar7 + 8))(plVar7,1);
      }
    }
  }
  pvVar4 = local_330;
  iVar5 = (int)local_328;
  local_368 = (void *)0x0;
  local_360 = 0;
  if (((int)local_328 != 0) && (iVar10 = (int)local_328 + -1, iVar10 != 0)) {
    if (iVar10 < 1) {
      memmove((void *)0x0,local_330,(size_t)((longlong)iVar10 * 2));
      *(undefined2 *)((longlong)iVar10 * 2) = 0;
      iVar8 = ((int)local_360 - iVar5) + iVar10;
      if (iVar8 != 0) {
        memmove((void *)((longlong)local_368 + (longlong)iVar5 * 2),
                (void *)((longlong)local_368 + 2),(longlong)iVar8 * 2);
      }
      local_360 = CONCAT44(local_360._4_4_,(int)local_360 + iVar10);
      FUN_1407f0c60(&local_368);
    }
    else {
      FUN_1407f1030(&local_368,local_328 & 0xffffffff);
      iVar5 = (int)local_360 + 1 + iVar10;
      local_360 = CONCAT44(local_360._4_4_,iVar5);
      if (local_360._4_4_ < iVar5) {
        FUN_1407f0b50(&local_368);
      }
      pvVar3 = local_368;
      memcpy(local_368,pvVar4,(longlong)iVar10 * 2);
      *(undefined2 *)((longlong)pvVar3 + (longlong)iVar10 * 2) = 0;
    }
  }
  plVar7 = (longlong *)0x0;
  local_398 = (longlong *)0x0;
  uStack_390 = (longlong *)0x0;
  FUN_1407f1030(&local_398,7);
  iVar5 = (int)uStack_390 + 7;
  uStack_390 = (longlong *)CONCAT44(uStack_390._4_4_,iVar5);
  if (uStack_390._4_4_ < iVar5) {
    FUN_1407f0b50(&local_398);
  }
  local_3a8 = 0x3f;
  FUN_1408b7170(local_398,7,":score");
  local_388 = &local_398;
  local_380 = &local_368;
  FUN_1408b96d0(local_a0,local_348,&local_388,0);
  if (local_398 != (longlong *)0x0) {
    FUN_141962110();
  }
  plVar6 = (longlong *)FUN_140db38c0(0x50);
  local_308 = plVar7;
  if (plVar6 != (longlong *)0x0) {
    plVar6[2] = 0;
    plVar6[3] = 0;
    plVar6[7] = 0;
    plVar6[9] = 0;
    *plVar6 = 0;
    plVar6[1] = 0;
    plVar6[4] = 0;
    *(undefined4 *)(plVar6 + 5) = 0;
    *(undefined4 *)((longlong)plVar6 + 0x2c) = 0x80;
    *(undefined4 *)(plVar6 + 6) = 0xffffffff;
    *(undefined4 *)((longlong)plVar6 + 0x34) = 0;
    plVar6[8] = 0;
    local_308 = plVar6;
  }
  plVar6 = (longlong *)FUN_140db38c0(0x18);
  if (plVar6 != (longlong *)0x0) {
    *(undefined4 *)(plVar6 + 1) = 1;
    *plVar6 = (longlong)&PTR_FUN_14408f610;
    *(undefined4 *)((longlong)plVar6 + 0xc) = 1;
    plVar6[2] = (longlong)local_308;
    plVar7 = plVar6;
  }
  plStack_300 = plVar7;
  FUN_1407e6c40(&local_308,local_308,local_308);
  local_398 = (longlong *)0x0;
  uStack_390 = (longlong *)0x0;
  FUN_1407f1030(&local_398,2);
  iVar5 = (int)uStack_390 + 2;
  uStack_390 = (longlong *)CONCAT44(uStack_390._4_4_,iVar5);
  if (uStack_390._4_4_ < iVar5) {
    FUN_1407f0b50(&local_398);
  }
  local_3a8 = 0x3f;
  FUN_1408b7170(local_398,2,&DAT_14408ee10);
  FUN_141a73490(local_308,&local_398,param_3);
  if (local_398 != (longlong *)0x0) {
    FUN_141962110();
  }
  local_340 = (void *)0x0;
  local_338 = 0;
  FUN_1408d5a00(&local_2d8,&local_340,0);
  plVar7 = plStack_300;
  local_398 = local_308;
  uStack_390 = plStack_300;
  if (plStack_300 != (longlong *)0x0) {
    *(int *)(plStack_300 + 1) = (int)plStack_300[1] + 1;
  }
  local_380 = (void **)FUN_1408ba550(&local_398);
  local_388 = local_380 + 2;
  FUN_1407e6c40(&local_388,local_388,local_388);
  FUN_1408bb650(&local_388,local_2d8,1);
  ppvVar2 = local_380;
  if (local_380 != (void **)0x0) {
    plVar6 = (longlong *)(local_380 + 1);
    *(int *)plVar6 = (int)*plVar6 + -1;
    if ((int)*plVar6 == 0) {
      (**(code **)*local_380)();
      piVar1 = (int *)((longlong)ppvVar2 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (**(code **)((longlong)*ppvVar2 + 8))(ppvVar2,1);
      }
    }
  }
  if (plVar7 != (longlong *)0x0) {
    plVar6 = plVar7 + 1;
    *(int *)plVar6 = (int)*plVar6 + -1;
    if ((int)*plVar6 == 0) {
      (**(code **)*plVar7)();
      piVar1 = (int *)((longlong)plVar7 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (**(code **)(*plVar7 + 8))(plVar7,1);
      }
    }
  }
  pvVar4 = local_340;
  iVar5 = (int)local_338;
  local_378 = (void *)0x0;
  local_370 = 0;
  if (((int)local_338 != 0) && (iVar10 = (int)local_338 + -1, iVar10 != 0)) {
    if (iVar10 < 1) {
      memmove((void *)0x0,local_340,(size_t)((longlong)iVar10 * 2));
      *(undefined2 *)((longlong)iVar10 * 2) = 0;
      iVar8 = ((int)local_370 - iVar5) + iVar10;
      if (iVar8 != 0) {
        memmove((void *)((longlong)local_378 + (longlong)iVar5 * 2),
                (void *)((longlong)local_378 + 2),(longlong)iVar8 * 2);
      }
      local_370 = CONCAT44(local_370._4_4_,(int)local_370 + iVar10);
      FUN_1407f0c60(&local_378);
    }
    else {
      FUN_1407f1030(&local_378,local_338 & 0xffffffff);
      iVar5 = (int)local_370 + 1 + iVar10;
      local_370 = CONCAT44(local_370._4_4_,iVar5);
      if (local_370._4_4_ < iVar5) {
        FUN_1407f0b50(&local_378);
      }
      pvVar3 = local_378;
      memcpy(local_378,pvVar4,(longlong)iVar10 * 2);
      *(undefined2 *)((longlong)iVar10 * 2 + (longlong)pvVar3) = 0;
    }
  }
  local_398 = (longlong *)0x0;
  uStack_390 = (longlong *)0x0;
  FUN_1407f1030(&local_398,9);
  iVar5 = (int)uStack_390 + 9;
  uStack_390 = (longlong *)CONCAT44(uStack_390._4_4_,iVar5);
  if (uStack_390._4_4_ < iVar5) {
    FUN_1407f0b50(&local_398);
  }
  local_3a8 = 0x3f;
  FUN_1408b7170(local_398,9,":version");
  local_388 = &local_398;
  local_380 = &local_378;
  FUN_1408b96d0(local_a0,local_348,&local_388,0);
  if (local_398 != (longlong *)0x0) {
    FUN_141962110();
  }
  local_398 = (longlong *)0x0;
  uStack_390 = (longlong *)0x0;
  FUN_1407f1030(&local_398,0x28);
  uStack_390._0_4_ = (int)uStack_390 + 0x28;
  if (uStack_390._4_4_ < (int)uStack_390) {
    FUN_1407f0b50(&local_398);
  }
  iVar10 = uStack_390._4_4_;
  iVar5 = (int)uStack_390;
  plVar7 = local_398;
  local_3a8 = 0x3f;
  FUN_1408b7170(local_398,0x28,"SET version = :version, score = :score ");
  if (local_110 != (longlong *)0x0) {
    FUN_141962110();
  }
  plVar6 = local_178;
  lVar9 = (longlong)local_170;
  local_108 = CONCAT44(iVar10,iVar5);
  local_110 = plVar7;
  local_2a8 = (void *)0x0;
  local_2a0 = local_170;
  if (local_170 == 0) {
    local_29c = 0;
  }
  else {
    FUN_1407f0780(&local_2a8,local_170,0);
    memcpy(local_2a8,plVar6,lVar9 * 2);
  }
  local_298 = 0;
  local_270 = 0x8000000000;
  uStack_268 = 0xffffffff;
  local_290 = 0;
  local_278 = 0;
  local_258 = 0;
  local_250 = 0;
  FUN_1408c57c0(&local_298,local_168);
  plVar7 = local_110;
  lVar9 = (longlong)(int)local_108;
  local_248 = local_118;
  local_247 = local_117;
  local_246 = local_116;
  local_240 = (void *)0x0;
  local_238 = (int)local_108;
  if ((int)local_108 == 0) {
    local_234 = 0;
  }
  else {
    FUN_1407f0780(&local_240,local_108 & 0xffffffff,0);
    memcpy(local_240,plVar7,lVar9 * 2);
  }
  pvVar4 = local_100;
  lVar9 = (longlong)(int)local_f8;
  local_230 = (void *)0x0;
  local_228 = (int)local_f8;
  if ((int)local_f8 == 0) {
    local_224 = 0;
  }
  else {
    FUN_1407f0780(&local_230,local_f8 & 0xffffffff,0);
    memcpy(local_230,pvVar4,lVar9 * 2);
  }
  local_220 = 0;
  local_1f8 = 0x8000000000;
  uStack_1f0 = 0xffffffff;
  local_218 = 0;
  local_200 = 0;
  local_1e0 = 0;
  local_1d8 = 0;
  FUN_1408c57c0(&local_220,local_f0);
  local_1d0 = 0;
  local_1a8 = 0x8000000000;
  uStack_1a0 = 0xffffffff;
  local_1c8 = 0;
  local_1b0 = 0;
  local_190 = 0;
  local_188 = 0;
  FUN_1408c57c0(&local_1d0,local_a0);
  FUN_140a44900(param_1,&local_2a8,4);
  if (local_378 != (void *)0x0) {
    FUN_141962110();
  }
  plVar7 = plStack_2d0;
  if (plStack_2d0 != (longlong *)0x0) {
    plVar6 = plStack_2d0 + 1;
    *(int *)plVar6 = (int)*plVar6 + -1;
    if ((int)*plVar6 == 0) {
      (**(code **)*plStack_2d0)(plStack_2d0);
      piVar1 = (int *)((longlong)plVar7 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (**(code **)(*plVar7 + 8))(plVar7,1);
      }
    }
  }
  if (local_340 != (void *)0x0) {
    FUN_141962110();
  }
  plVar7 = plStack_300;
  if (plStack_300 != (longlong *)0x0) {
    plVar6 = plStack_300 + 1;
    *(int *)plVar6 = (int)*plVar6 + -1;
    if ((int)*plVar6 == 0) {
      (**(code **)*plStack_300)(plStack_300);
      piVar1 = (int *)((longlong)plVar7 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (**(code **)(*plVar7 + 8))(plVar7,1);
      }
    }
  }
  if (local_368 != (void *)0x0) {
    FUN_141962110();
  }
  plVar7 = plStack_2c0;
  if (plStack_2c0 != (longlong *)0x0) {
    plVar6 = plStack_2c0 + 1;
    *(int *)plVar6 = (int)*plVar6 + -1;
    if ((int)*plVar6 == 0) {
      (**(code **)*plStack_2c0)(plStack_2c0);
      piVar1 = (int *)((longlong)plVar7 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (**(code **)(*plVar7 + 8))(plVar7,1);
      }
    }
  }
  if (local_330 != (void *)0x0) {
    FUN_141962110();
  }
  plVar7 = plStack_2f0;
  if (plStack_2f0 != (longlong *)0x0) {
    plVar6 = plStack_2f0 + 1;
    *(int *)plVar6 = (int)*plVar6 + -1;
    if ((int)*plVar6 == 0) {
      (**(code **)*plStack_2f0)(plStack_2f0);
      piVar1 = (int *)((longlong)plVar7 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (**(code **)(*plVar7 + 8))(plVar7,1);
      }
    }
  }
  if (local_358 != (void *)0x0) {
    FUN_141962110();
  }
  if (local_2b0 != (longlong *)0x0) {
    plVar7 = local_2b0 + 1;
    *(int *)plVar7 = (int)*plVar7 + -1;
    if ((int)*plVar7 == 0) {
      (**(code **)*local_2b0)(local_2b0);
      piVar1 = (int *)((longlong)local_2b0 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (**(code **)(*local_2b0 + 8))(local_2b0,1);
      }
    }
  }
  if (local_320 != (void *)0x0) {
    FUN_141962110();
  }
  plVar7 = plStack_2e0;
  if (plStack_2e0 != (longlong *)0x0) {
    plVar6 = plStack_2e0 + 1;
    *(int *)plVar6 = (int)*plVar6 + -1;
    if ((int)*plVar6 == 0) {
      (**(code **)*plStack_2e0)(plStack_2e0);
      piVar1 = (int *)((longlong)plVar7 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (**(code **)(*plVar7 + 8))(plVar7,1);
      }
    }
  }
  local_58 = 0;
  if (local_60 != 0) {
    FUN_141962110();
  }
  FUN_1408de910(local_a0,0);
  if (local_80 != 0) {
    FUN_141962110();
  }
  if (local_a0[0] != 0) {
    FUN_141962110();
  }
  local_a8 = 0;
  if (local_b0 != 0) {
    FUN_141962110();
  }
  FUN_1408de910(local_f0,0);
  if (local_d0 != 0) {
    FUN_141962110();
  }
  if (local_f0[0] != 0) {
    FUN_141962110();
  }
  if (local_100 != (void *)0x0) {
    FUN_141962110();
  }
  if (local_110 != (longlong *)0x0) {
    FUN_141962110();
  }
  local_120 = 0;
  if (local_128 != 0) {
    FUN_141962110();
  }
  FUN_1408de910(local_168,0);
  if (local_148 != 0) {
    FUN_141962110();
  }
  if (local_168[0] != 0) {
    FUN_141962110();
  }
  if (local_178 != (longlong *)0x0) {
    FUN_141962110();
  }
  if (*param_2 != 0) {
    FUN_141962110();
  }
  if (*param_3 != 0) {
    FUN_141962110();
  }
  return;
}


