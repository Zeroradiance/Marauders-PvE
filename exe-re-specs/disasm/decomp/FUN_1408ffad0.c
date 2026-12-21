
void FUN_1408ffad0(longlong param_1)

{
  longlong *plVar1;
  int *piVar2;
  longlong *plVar3;
  longlong lVar4;
  char cVar5;
  int iVar6;
  longlong *plVar7;
  undefined8 uVar8;
  undefined8 *puVar9;
  undefined1 local_res10 [8];
  longlong *local_1c8;
  longlong *local_1c0;
  code *local_1b8;
  undefined8 uStack_1b0;
  longlong local_1a8;
  undefined8 local_1a0;
  longlong local_198;
  undefined8 local_190;
  longlong local_188;
  undefined8 local_180;
  longlong local_178;
  undefined8 local_170;
  longlong local_168;
  undefined8 local_160;
  longlong local_158;
  undefined8 local_150;
  longlong local_148;
  undefined8 local_140;
  longlong local_138;
  undefined8 local_130;
  longlong local_128;
  undefined8 local_120;
  longlong local_118;
  undefined8 local_110;
  longlong local_108;
  undefined8 local_100;
  longlong local_f8;
  undefined8 local_f0;
  longlong local_e8;
  undefined8 local_e0;
  longlong local_d8;
  undefined8 local_d0;
  longlong local_c8;
  undefined8 local_c0;
  longlong local_b8;
  undefined8 local_b0;
  longlong *local_a8;
  longlong *local_a0;
  longlong local_98 [4];
  longlong *local_78;
  longlong *local_70;
  longlong *local_68;
  longlong *local_60;
  undefined8 local_58;
  longlong *local_50;
  longlong local_48 [2];
  undefined4 local_38;
  undefined4 uStack_34;
  undefined4 uStack_30;
  uint uStack_2c;
  
  plVar7 = (longlong *)FUN_140db38c0(0x50);
  local_1c0 = (longlong *)0x0;
  local_1c8 = local_1c0;
  if (plVar7 != (longlong *)0x0) {
    *plVar7 = 0;
    plVar7[1] = 0;
    plVar7[4] = 0;
    *(undefined4 *)(plVar7 + 5) = 0;
    *(undefined4 *)((longlong)plVar7 + 0x2c) = 0x80;
    *(undefined4 *)(plVar7 + 6) = 0xffffffff;
    *(undefined4 *)((longlong)plVar7 + 0x34) = 0;
    plVar7[8] = 0;
    *(undefined4 *)(plVar7 + 9) = 0;
    local_1c8 = plVar7;
  }
  plVar7 = (longlong *)FUN_140db38c0(0x18);
  if (plVar7 != (longlong *)0x0) {
    *(undefined4 *)(plVar7 + 1) = 1;
    *plVar7 = (longlong)&PTR_FUN_14408f610;
    *(undefined4 *)((longlong)plVar7 + 0xc) = 1;
    plVar7[2] = (longlong)local_1c8;
    local_1c0 = plVar7;
  }
  FUN_1407e6c40(&local_1c8,local_1c8,local_1c8);
  local_1a8 = 0;
  local_1a0 = 0;
  FUN_1407f1030(&local_1a8,5);
  iVar6 = (int)local_1a0 + 5;
  local_1a0 = CONCAT44(local_1a0._4_4_,iVar6);
  if (local_1a0._4_4_ < iVar6) {
    FUN_1407f0b50(&local_1a8);
  }
  FUN_1408b7170(local_1a8,5,&DAT_14408e6dc,5,0x3f);
  FUN_141a73020(local_1c8,&local_1a8,1);
  if (local_1a8 != 0) {
    FUN_141962110();
  }
  local_198 = 0;
  local_190 = 0;
  FUN_1407f1030(&local_198,0xc);
  iVar6 = (int)local_190 + 0xc;
  local_190 = CONCAT44(local_190._4_4_,iVar6);
  if (local_190._4_4_ < iVar6) {
    FUN_1407f0b50(&local_198);
  }
  FUN_1408b7170(local_198,0xc,"displayName",0xc,0x3f);
  plVar7 = local_1c8;
  uVar8 = FUN_1408e5a80(local_48);
  FUN_141a73490(plVar7,&local_198,uVar8);
  if (local_48[0] != 0) {
    FUN_141962110();
  }
  if (local_198 != 0) {
    FUN_141962110();
  }
  local_188 = 0;
  local_180 = 0;
  FUN_1407f1030(&local_188,0x11);
  iVar6 = (int)local_180 + 0x11;
  local_180 = CONCAT44(local_180._4_4_,iVar6);
  if (local_180._4_4_ < iVar6) {
    FUN_1407f0b50(&local_188);
  }
  FUN_1408b7170(local_188,0x11,"platformPlayerId",0x11,0x3f);
  cVar5 = SteamAPI_Init();
  if (cVar5 == '\0') {
    local_98[0] = 0;
    local_98[1] = 0;
  }
  else {
    puVar9 = (undefined8 *)SteamInternal_ContextInit(&PTR_FUN_1454c3c08);
    puVar9 = (undefined8 *)
             (**(code **)(*(longlong *)*puVar9 + 0x10))((longlong *)*puVar9,local_res10);
    FUN_141922840(local_98,L"%llu",*puVar9);
  }
  FUN_141a73490(local_1c8,&local_188,local_98);
  if (local_98[0] != 0) {
    FUN_141962110();
  }
  if (local_188 != 0) {
    FUN_141962110();
  }
  local_168 = 0;
  local_160 = 0;
  FUN_1407f1030(&local_168,0xf);
  iVar6 = (int)local_160 + 0xf;
  local_160 = CONCAT44(local_160._4_4_,iVar6);
  if (local_160._4_4_ < iVar6) {
    FUN_1407f0b50(&local_168);
  }
  FUN_1408b7170(local_168,0xf,"ProjectHarlock",0xf,0x3f);
  local_178 = 0;
  local_170 = 0;
  FUN_1407f1030(&local_178,7);
  iVar6 = (int)local_170 + 7;
  local_170 = CONCAT44(local_170._4_4_,iVar6);
  if (local_170._4_4_ < iVar6) {
    FUN_1407f0b50(&local_178);
  }
  FUN_1408b7170(local_178,7,"gameId",7,0x3f);
  FUN_141a73490(local_1c8,&local_178,&local_168);
  if (local_178 != 0) {
    FUN_141962110();
  }
  if (local_168 != 0) {
    FUN_141962110();
  }
  local_148 = 0;
  local_140 = 0;
  FUN_1407f1030(&local_148,6);
  iVar6 = (int)local_140 + 6;
  local_140 = CONCAT44(local_140._4_4_,iVar6);
  if (local_140._4_4_ < iVar6) {
    FUN_1407f0b50(&local_148);
  }
  FUN_1408b7170(local_148,6,"steam",6,0x3f);
  local_158 = 0;
  local_150 = 0;
  FUN_1407f1030(&local_158,0xb);
  iVar6 = (int)local_150 + 0xb;
  local_150 = CONCAT44(local_150._4_4_,iVar6);
  if (local_150._4_4_ < iVar6) {
    FUN_1407f0b50(&local_158);
  }
  FUN_1408b7170(local_158,0xb,"platformId",0xb,0x3f);
  FUN_141a73490(local_1c8,&local_158,&local_148);
  if (local_158 != 0) {
    FUN_141962110();
  }
  if (local_148 != 0) {
    FUN_141962110();
  }
  local_128 = 0;
  local_120 = 0;
  FUN_1407f1030(&local_128,3);
  iVar6 = (int)local_120 + 3;
  local_120 = CONCAT44(local_120._4_4_,iVar6);
  if (local_120._4_4_ < iVar6) {
    FUN_1407f0b50(&local_128);
  }
  FUN_1408b7170(local_128,3,&DAT_14408e73c,3,0x3f);
  local_138 = 0;
  local_130 = 0;
  FUN_1407f1030(&local_138,9);
  iVar6 = (int)local_130 + 9;
  local_130 = CONCAT44(local_130._4_4_,iVar6);
  if (local_130._4_4_ < iVar6) {
    FUN_1407f0b50(&local_138);
  }
  FUN_1408b7170(local_138,9,"deviceId",9,0x3f);
  FUN_141a73490(local_1c8,&local_138,&local_128);
  if (local_138 != 0) {
    FUN_141962110();
  }
  if (local_128 != 0) {
    FUN_141962110();
  }
  local_108 = 0;
  local_100 = 0;
  FUN_1407f1030(&local_108,6);
  iVar6 = (int)local_100 + 6;
  local_100 = CONCAT44(local_100._4_4_,iVar6);
  if (local_100._4_4_ < iVar6) {
    FUN_1407f0b50(&local_108);
  }
  FUN_1408b7170(local_108,6,"steam",6,0x3f);
  local_118 = 0;
  local_110 = 0;
  FUN_1407f1030(&local_118,9);
  iVar6 = (int)local_110 + 9;
  local_110 = CONCAT44(local_110._4_4_,iVar6);
  if (local_110._4_4_ < iVar6) {
    FUN_1407f0b50(&local_118);
  }
  FUN_1408b7170(local_118,9,"authType",9,0x3f);
  FUN_141a73490(local_1c8,&local_118,&local_108);
  if (local_118 != 0) {
    FUN_141962110();
  }
  if (local_108 != 0) {
    FUN_141962110();
  }
  local_e8 = 0;
  local_e0 = 0;
  FUN_1407f1030(&local_e8,6);
  iVar6 = (int)local_e0 + 6;
  local_e0 = CONCAT44(local_e0._4_4_,iVar6);
  if (local_e0._4_4_ < iVar6) {
    FUN_1407f0b50(&local_e8);
  }
  FUN_1408b7170(local_e8,6,"0.0.1",6,0x3f);
  local_f8 = 0;
  local_f0 = 0;
  FUN_1407f1030(&local_f8,0xc);
  iVar6 = (int)local_f0 + 0xc;
  local_f0 = CONCAT44(local_f0._4_4_,iVar6);
  if (local_f0._4_4_ < iVar6) {
    FUN_1407f0b50(&local_f8);
  }
  FUN_1408b7170(local_f8,0xc,"coreVersion",0xc,0x3f);
  FUN_141a73490(local_1c8,&local_f8,&local_e8);
  if (local_f8 != 0) {
    FUN_141962110();
  }
  if (local_e8 != 0) {
    FUN_141962110();
  }
  local_98[2] = 0;
  local_98[3] = 0;
  FUN_1408d5a00(&local_58,local_98 + 2,0);
  plVar7 = local_1c0;
  local_68 = local_1c8;
  local_60 = local_1c0;
  if (local_1c0 != (longlong *)0x0) {
    *(int *)(local_1c0 + 1) = (int)local_1c0[1] + 1;
  }
  local_70 = (longlong *)FUN_1408ba550(&local_68);
  local_78 = local_70 + 2;
  FUN_1407e6c40(&local_78,local_78,local_78);
  cVar5 = FUN_1408bb650(&local_78,local_58,1);
  plVar3 = local_70;
  if (local_70 != (longlong *)0x0) {
    plVar1 = local_70 + 1;
    *(int *)plVar1 = (int)*plVar1 + -1;
    if ((int)*plVar1 == 0) {
      (**(code **)*local_70)(local_70);
      piVar2 = (int *)((longlong)plVar3 + 0xc);
      *piVar2 = *piVar2 + -1;
      if (*piVar2 == 0) {
        (**(code **)(*plVar3 + 8))(plVar3,1);
      }
    }
  }
  if (plVar7 != (longlong *)0x0) {
    plVar3 = plVar7 + 1;
    *(int *)plVar3 = (int)*plVar3 + -1;
    if ((int)*plVar3 == 0) {
      (**(code **)*plVar7)(plVar7);
      piVar2 = (int *)((longlong)plVar7 + 0xc);
      *piVar2 = *piVar2 + -1;
      if (*piVar2 == 0) {
        (**(code **)(*plVar7 + 8))(plVar7,1);
      }
    }
  }
  if (cVar5 != '\0') {
    local_b8 = 0;
    local_b0 = 0;
    FUN_1407f1030(&local_b8,0x3a);
    iVar6 = (int)local_b0 + 0x3a;
    local_b0 = CONCAT44(local_b0._4_4_,iVar6);
    if (local_b0._4_4_ < iVar6) {
      FUN_1407f0b50(&local_b8);
    }
    FUN_1408b7170(local_b8,0x3a,"https://2-0-0.play.qa.t17os.t17service.com/auth/get-token",0x3a,
                  0x3f);
    (**(code **)(**(longlong **)(param_1 + 0x2608) + 0x40))
              (*(longlong **)(param_1 + 0x2608),&local_a8);
    uStack_2c = uStack_1b0._4_4_;
    local_1b8 = FUN_1408f35c0;
    uStack_1b0 = (ulonglong)uStack_1b0._4_4_ << 0x20;
    local_38 = 0x408f35c0;
    uStack_34 = 1;
    uStack_30 = 0;
    uVar8 = (**(code **)(*local_a8 + 0xb0))();
    thunk_FUN_146bc23f0(uVar8,param_1,&local_38);
    (**(code **)(*local_a8 + 0x50))(local_a8,&local_b8);
    local_c8 = 0;
    local_c0 = 0;
    FUN_1407f1030(&local_c8,0x11);
    iVar6 = (int)local_c0 + 0x11;
    local_c0 = CONCAT44(local_c0._4_4_,iVar6);
    if (local_c0._4_4_ < iVar6) {
      FUN_1407f0b50(&local_c8);
    }
    FUN_1408b7170(local_c8,0x11,"application/json",0x11,0x3f);
    local_d8 = 0;
    local_d0 = 0;
    FUN_1407f1030(&local_d8,0xd);
    iVar6 = (int)local_d0 + 0xd;
    local_d0 = CONCAT44(local_d0._4_4_,iVar6);
    if (local_d0._4_4_ < iVar6) {
      FUN_1407f0b50(&local_d8);
    }
    FUN_1408b7170(local_d8,0xd,"Content-Type",0xd,0x3f);
    (**(code **)(*local_a8 + 0x80))(local_a8,&local_d8,&local_c8);
    if (local_d8 != 0) {
      FUN_141962110();
    }
    if (local_c8 != 0) {
      FUN_141962110();
    }
    local_1b8 = (code *)0x0;
    uStack_1b0 = 0;
    FUN_1407f1030(&local_1b8,5);
    iVar6 = (int)uStack_1b0 + 5;
    uStack_1b0 = CONCAT44(uStack_1b0._4_4_,iVar6);
    if ((int)uStack_1b0._4_4_ < iVar6) {
      FUN_1407f0b50(&local_1b8);
    }
    FUN_1408b7170(local_1b8,5,&DAT_14408e450,5,0x3f);
    (**(code **)(*local_a8 + 0x48))(local_a8,&local_1b8);
    if (local_1b8 != (code *)0x0) {
      FUN_141962110();
    }
    (**(code **)(*local_a8 + 0x68))(local_a8,local_98 + 2);
    (**(code **)(*local_a8 + 0xa8))();
    if (local_a0 != (longlong *)0x0) {
      LOCK();
      plVar7 = local_a0 + 1;
      lVar4 = *plVar7;
      *(int *)plVar7 = (int)*plVar7 + -1;
      UNLOCK();
      if ((int)lVar4 == 1) {
        (**(code **)*local_a0)(local_a0);
        LOCK();
        piVar2 = (int *)((longlong)local_a0 + 0xc);
        iVar6 = *piVar2;
        *piVar2 = *piVar2 + -1;
        UNLOCK();
        if (iVar6 == 1) {
          (**(code **)(*local_a0 + 8))(local_a0,1);
        }
      }
    }
    if (local_b8 != 0) {
      FUN_141962110();
    }
  }
  if (local_50 != (longlong *)0x0) {
    plVar7 = local_50 + 1;
    *(int *)plVar7 = (int)*plVar7 + -1;
    if ((int)*plVar7 == 0) {
      (**(code **)*local_50)(local_50);
      piVar2 = (int *)((longlong)local_50 + 0xc);
      *piVar2 = *piVar2 + -1;
      if (*piVar2 == 0) {
        (**(code **)(*local_50 + 8))(local_50,1);
      }
    }
  }
  if (local_98[2] != 0) {
    FUN_141962110();
  }
  plVar7 = local_1c0;
  if (local_1c0 != (longlong *)0x0) {
    plVar3 = local_1c0 + 1;
    *(int *)plVar3 = (int)*plVar3 + -1;
    if ((int)*plVar3 == 0) {
      (**(code **)*local_1c0)(local_1c0);
      piVar2 = (int *)((longlong)plVar7 + 0xc);
      *piVar2 = *piVar2 + -1;
      if (*piVar2 == 0) {
        (**(code **)(*plVar7 + 8))(plVar7,1);
      }
    }
  }
  return;
}


