
/* WARNING: Function: __security_check_cookie replaced with injection: security_check_cookie */

void FUN_1408d77b0(undefined8 param_1,longlong *param_2)

{
  int *piVar1;
  void *pvVar2;
  void *_Src;
  int iVar3;
  undefined4 uVar4;
  longlong **pplVar5;
  longlong **pplVar6;
  undefined8 uVar7;
  int iVar8;
  undefined2 *puVar9;
  longlong *plVar10;
  int iVar11;
  longlong *plVar12;
  int iVar13;
  longlong *plVar14;
  undefined1 auStack_3a8 [32];
  undefined4 local_388;
  undefined8 local_380;
  longlong *local_378;
  undefined8 local_370;
  void *local_368;
  undefined8 local_360;
  undefined1 local_358 [8];
  void *local_350;
  ulonglong local_348;
  longlong **local_340;
  longlong **local_338;
  longlong **local_330;
  longlong **local_328;
  undefined8 local_320;
  longlong *local_318;
  undefined8 local_310;
  longlong *local_308;
  undefined1 local_300 [344];
  longlong *local_1a8;
  int local_1a0;
  int local_19c;
  longlong *local_100;
  int local_f8;
  int local_f4;
  undefined1 local_f0 [80];
  undefined1 local_a0 [88];
  ulonglong local_48;
  
  local_48 = DAT_1457d2080 ^ (ulonglong)auStack_3a8;
  local_320 = param_1;
  local_318 = param_2;
  FUN_1408c0340(&local_1a8);
  pplVar6 = (longlong **)0x0;
  local_378 = (longlong *)0x0;
  local_370 = (longlong *)0x0;
  FUN_1407f1030(&local_378,0xc);
  local_370._0_4_ = (int)local_370 + 0xc;
  if (local_370._4_4_ < (int)local_370) {
    FUN_1407f0b50(&local_378);
  }
  iVar11 = local_370._4_4_;
  iVar3 = (int)local_370;
  plVar12 = local_378;
  local_388 = CONCAT22(local_388._2_2_,0x3f);
  FUN_1408b7170(local_378,0xc,"Leaderboard");
  if (local_1a8 != (longlong *)0x0) {
    FUN_141962110();
  }
  local_1a8 = plVar12;
  local_378 = (longlong *)0x0;
  local_370 = (longlong *)0x0;
  local_1a0 = iVar3;
  local_19c = iVar11;
  FUN_1407f1030(&local_378,0x14);
  local_370._0_4_ = (int)local_370 + 0x14;
  if (local_370._4_4_ < (int)local_370) {
    FUN_1407f0b50(&local_378);
  }
  iVar11 = local_370._4_4_;
  iVar3 = (int)local_370;
  plVar12 = local_378;
  local_388 = CONCAT22(local_388._2_2_,0x3f);
  FUN_1408b7170(local_378,0x14,"#playername = :name");
  if (local_100 != (longlong *)0x0) {
    FUN_141962110();
  }
  local_100 = plVar12;
  local_f8 = iVar3;
  local_f4 = iVar11;
  pplVar5 = (longlong **)FUN_140db38c0(0x50);
  local_340 = pplVar6;
  if (pplVar5 != (longlong **)0x0) {
    pplVar5[2] = (longlong *)0x0;
    pplVar5[3] = (longlong *)0x0;
    pplVar5[7] = (longlong *)0x0;
    pplVar5[9] = (longlong *)0x0;
    *pplVar5 = (longlong *)0x0;
    pplVar5[1] = (longlong *)0x0;
    pplVar5[4] = (longlong *)0x0;
    *(undefined4 *)(pplVar5 + 5) = 0;
    *(undefined4 *)((longlong)pplVar5 + 0x2c) = 0x80;
    *(undefined4 *)(pplVar5 + 6) = 0xffffffff;
    *(undefined4 *)((longlong)pplVar5 + 0x34) = 0;
    pplVar5[8] = (longlong *)0x0;
    local_340 = pplVar5;
  }
  pplVar5 = (longlong **)FUN_140db38c0(0x18);
  if (pplVar5 != (longlong **)0x0) {
    *(undefined4 *)(pplVar5 + 1) = 1;
    *pplVar5 = (longlong *)&PTR_FUN_14408f610;
    *(undefined4 *)((longlong)pplVar5 + 0xc) = 1;
    pplVar5[2] = (longlong *)local_340;
    pplVar6 = pplVar5;
  }
  local_338 = pplVar6;
  FUN_1407e6c40(&local_340,local_340,local_340);
  local_378 = (longlong *)0x0;
  local_370 = (longlong *)0x0;
  FUN_1407f1030(&local_378,2);
  iVar3 = (int)local_370 + 2;
  local_370 = (longlong *)CONCAT44(local_370._4_4_,iVar3);
  if (local_370._4_4_ < iVar3) {
    FUN_1407f0b50(&local_378);
  }
  local_388 = CONCAT22(local_388._2_2_,0x3f);
  FUN_1408b7170(local_378,2,&DAT_14408ee10);
  FUN_141a73490(local_340,&local_378,param_2);
  if (local_378 != (longlong *)0x0) {
    FUN_141962110();
  }
  local_378 = (longlong *)0x0;
  local_370 = (longlong *)0x0;
  FUN_1407f1030(&local_378,0xb);
  local_370._0_4_ = (int)local_370 + 0xb;
  if (local_370._4_4_ < (int)local_370) {
    FUN_1407f0b50(&local_378);
  }
  iVar11 = local_370._4_4_;
  iVar3 = (int)local_370;
  plVar12 = local_378;
  local_388 = CONCAT22(local_388._2_2_,0x3f);
  FUN_1408b7170(local_378,0xb,"playername");
  local_378 = (longlong *)0x0;
  local_370 = (longlong *)0x0;
  FUN_1407f1030(&local_378,0xc);
  iVar13 = (int)local_370 + 0xc;
  local_370 = (longlong *)CONCAT44(local_370._4_4_,iVar13);
  iVar8 = local_370._4_4_;
  if (local_370._4_4_ < iVar13) {
    FUN_1407f0b50(&local_378);
    iVar8 = local_370._4_4_;
    iVar13 = (int)local_370;
  }
  plVar14 = local_378;
  local_388 = CONCAT22(local_388._2_2_,0x3f);
  FUN_1408b7170(local_378,0xc,"#playername");
  FUN_1408c8800(local_f0,&local_378);
  if (local_370 == (longlong *)0x0) {
    plVar10 = (longlong *)0x0;
  }
  else {
    *local_370 = (longlong)plVar14;
    plVar14 = (longlong *)0x0;
    *(int *)(local_370 + 1) = iVar13;
    *(int *)((longlong)local_370 + 0xc) = iVar8;
    local_370[2] = (longlong)plVar12;
    plVar12 = (longlong *)0x0;
    *(int *)((longlong)local_370 + 0x1c) = iVar11;
    *(int *)(local_370 + 3) = iVar3;
    *(undefined4 *)(local_370 + 4) = 0xffffffff;
    plVar10 = local_370;
  }
  iVar3 = 0;
  if ((int)plVar10[1] == 0) {
    puVar9 = &DAT_1440413c0;
  }
  else {
    puVar9 = (undefined2 *)*plVar10;
    iVar3 = (int)plVar10[1] + -1;
  }
  uVar4 = FUN_1407e2500(iVar3,puVar9);
  local_380 = 0;
  local_388 = local_378._0_4_;
  FUN_1408ddfc0(local_f0,local_358,uVar4,plVar10);
  if (plVar14 != (longlong *)0x0) {
    FUN_141962110(plVar14);
  }
  if (plVar12 != (longlong *)0x0) {
    FUN_141962110(plVar12);
  }
  local_350 = (void *)0x0;
  local_348 = 0;
  FUN_1408d5a00(&local_310,&local_350,0);
  pplVar6 = local_338;
  local_330 = local_340;
  local_328 = local_338;
  if (local_338 != (longlong **)0x0) {
    *(int *)(local_338 + 1) = *(int *)(local_338 + 1) + 1;
  }
  local_370 = (longlong *)FUN_1408ba550(&local_330);
  local_378 = local_370 + 2;
  FUN_1407e6c40(&local_378,local_378,local_378);
  FUN_1408bb650(&local_378,local_310,1);
  plVar12 = local_370;
  if (local_370 != (longlong *)0x0) {
    plVar14 = local_370 + 1;
    *(int *)plVar14 = (int)*plVar14 + -1;
    if ((int)*plVar14 == 0) {
      (**(code **)*local_370)();
      piVar1 = (int *)((longlong)plVar12 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (**(code **)(*plVar12 + 8))(plVar12,1);
      }
    }
  }
  if (pplVar6 != (longlong **)0x0) {
    pplVar5 = pplVar6 + 1;
    *(int *)pplVar5 = *(int *)pplVar5 + -1;
    if (*(int *)pplVar5 == 0) {
      (*(code *)**pplVar6)();
      piVar1 = (int *)((longlong)pplVar6 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (*(code *)(*pplVar6)[1])(pplVar6,1);
      }
    }
  }
  _Src = local_350;
  iVar3 = (int)local_348;
  local_368 = (void *)0x0;
  local_360 = 0;
  if (((int)local_348 != 0) && (iVar11 = (int)local_348 + -1, iVar11 != 0)) {
    if (iVar11 < 1) {
      memmove((void *)0x0,local_350,(size_t)((longlong)iVar11 * 2));
      *(undefined2 *)((longlong)iVar11 * 2) = 0;
      iVar8 = ((int)local_360 - iVar3) + iVar11;
      if (iVar8 != 0) {
        memmove((void *)((longlong)local_368 + (longlong)iVar3 * 2),
                (void *)((longlong)local_368 + 2),(longlong)iVar8 * 2);
      }
      local_360 = CONCAT44(local_360._4_4_,(int)local_360 + iVar11);
      FUN_1407f0c60(&local_368);
    }
    else {
      FUN_1407f1030(&local_368,local_348 & 0xffffffff);
      iVar3 = (int)local_360 + 1 + iVar11;
      local_360 = CONCAT44(local_360._4_4_,iVar3);
      if (local_360._4_4_ < iVar3) {
        FUN_1407f0b50(&local_368);
      }
      pvVar2 = local_368;
      memcpy(local_368,_Src,(longlong)iVar11 * 2);
      *(undefined2 *)((longlong)pvVar2 + (longlong)iVar11 * 2) = 0;
    }
  }
  local_378 = (longlong *)0x0;
  local_370 = (longlong *)0x0;
  FUN_1407f1030(&local_378,6);
  iVar3 = (int)local_370 + 6;
  local_370 = (longlong *)CONCAT44(local_370._4_4_,iVar3);
  if (local_370._4_4_ < iVar3) {
    FUN_1407f0b50(&local_378);
  }
  local_388 = CONCAT22(local_388._2_2_,0x3f);
  FUN_1408b7170(local_378,6,":name");
  local_330 = &local_378;
  local_328 = &local_368;
  FUN_1408b96d0(local_a0,local_358,&local_330,0);
  if (local_378 != (longlong *)0x0) {
    FUN_141962110();
  }
  uVar7 = FUN_1408c01f0(local_300,&local_1a8);
  FUN_140a44650(local_320,uVar7,3);
  if (local_368 != (void *)0x0) {
    FUN_141962110();
  }
  if (local_308 != (longlong *)0x0) {
    plVar12 = local_308 + 1;
    *(int *)plVar12 = (int)*plVar12 + -1;
    if ((int)*plVar12 == 0) {
      (**(code **)*local_308)(local_308);
      piVar1 = (int *)((longlong)local_308 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (**(code **)(*local_308 + 8))(local_308,1);
      }
    }
  }
  if (local_350 != (void *)0x0) {
    FUN_141962110();
  }
  pplVar6 = local_338;
  if (local_338 != (longlong **)0x0) {
    pplVar5 = local_338 + 1;
    *(int *)pplVar5 = *(int *)pplVar5 + -1;
    if (*(int *)pplVar5 == 0) {
      (*(code *)**local_338)(local_338);
      piVar1 = (int *)((longlong)pplVar6 + 0xc);
      *piVar1 = *piVar1 + -1;
      if (*piVar1 == 0) {
        (*(code *)(*pplVar6)[1])(pplVar6,1);
      }
    }
  }
  FUN_1408c3b80(&local_1a8);
  if (*local_318 != 0) {
    FUN_141962110();
  }
  return;
}


