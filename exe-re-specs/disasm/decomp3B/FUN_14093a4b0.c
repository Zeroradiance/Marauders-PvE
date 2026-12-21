
/* WARNING: Function: __security_check_cookie replaced with injection: security_check_cookie */

void FUN_14093a4b0(longlong param_1,longlong *param_2,longlong *param_3)

{
  undefined8 *puVar1;
  char cVar2;
  void *_Src;
  longlong *plVar3;
  int iVar4;
  undefined4 uVar5;
  int iVar6;
  int iVar7;
  longlong lVar8;
  undefined2 *puVar9;
  longlong *plVar10;
  undefined2 *puVar11;
  ulonglong uVar12;
  uint uVar13;
  ulonglong uVar14;
  int iVar15;
  undefined2 *puVar16;
  longlong lVar17;
  uint *puVar18;
  undefined1 auStack_318 [32];
  int local_2f8;
  undefined8 local_2f0;
  undefined2 *local_2e8;
  undefined8 local_2e0;
  undefined2 *local_2d8;
  int local_2d0;
  int local_2cc;
  longlong local_2c8;
  undefined8 local_2c0;
  undefined8 local_2b8;
  uint *puStack_2b0;
  undefined4 local_2a8;
  int iStack_2a4;
  uint uStack_2a0;
  undefined4 uStack_29c;
  undefined8 local_280;
  longlong *local_278;
  longlong *local_270;
  longlong *local_268;
  uint uStack_260;
  uint uStack_25c;
  uint *local_258;
  uint uStack_250;
  int iStack_24c;
  undefined8 local_248;
  undefined8 local_230;
  longlong local_228;
  undefined8 local_220;
  uint local_218 [4];
  uint *local_208;
  int local_200;
  undefined4 local_1fc;
  int local_1f8;
  int local_1f4;
  longlong local_1e8;
  undefined4 local_1e0;
  longlong *local_1d8;
  undefined8 uStack_1d0;
  undefined8 local_1c8;
  undefined8 uStack_1c0;
  undefined8 uStack_1b8;
  longlong local_1b0;
  undefined8 uStack_1a8;
  undefined8 local_1a0;
  ulonglong uStack_198;
  undefined2 local_188 [64];
  undefined2 *local_108;
  undefined2 *local_100;
  int local_f8;
  undefined2 local_e8 [64];
  undefined2 *local_68;
  undefined2 *local_60;
  int local_58;
  ulonglong local_48;
  
  local_48 = DAT_1457d2080 ^ (ulonglong)auStack_318;
  local_278 = param_2;
  local_270 = param_3;
  if (1 < *(int *)(param_1 + 0x1678)) {
    if (*(int *)(param_1 + 0x1678) == 0) {
      puVar11 = &DAT_1440413c0;
    }
    else {
      puVar11 = *(undefined2 **)(param_1 + 0x1670);
    }
    lVar8 = FUN_1408bd7c0(local_e8,puVar11);
    lVar17 = -1;
    local_1d8 = (longlong *)0x0;
    uStack_1d0 = 0;
    local_1c8 = 0;
    uStack_1c0 = 0;
    do {
      lVar17 = lVar17 + 1;
    } while (*(char *)(*(longlong *)(lVar8 + 0x88) + lVar17) != '\0');
    FUN_1408bcd20(&local_1d8);
    if (local_68 != (undefined2 *)0x0) {
      FUN_141962110();
    }
    local_280 = 0;
    local_230 = 0;
    (**(code **)(**(longlong **)(param_1 + 0xfc0) + 0x98))
              (*(longlong **)(param_1 + 0xfc0),&local_1d8,&local_2b8,&local_268);
    if (0xf < uStack_1c0) {
      FUN_14096f260(&local_1d8,local_1d8);
    }
  }
  local_228 = 0;
  local_220 = 0;
  local_208 = (uint *)0x0;
  local_200 = 0;
  local_1fc = 0x80;
  local_1f8 = -1;
  local_1f4 = 0;
  local_1e8 = 0;
  local_1e0 = 0;
  local_2e8 = (undefined2 *)0x0;
  local_2e0 = 0;
  FUN_1407f1030(&local_2e8,7);
  local_2e0._0_4_ = (int)local_2e0 + 7;
  if (local_2e0._4_4_ < (int)local_2e0) {
    FUN_1407f0b50(&local_2e8);
  }
  iVar4 = local_2e0._4_4_;
  iVar7 = (int)local_2e0;
  puVar11 = local_2e8;
  local_2f8 = CONCAT22(local_2f8._2_2_,0x3f);
  FUN_1408b7170(local_2e8,7,"region");
  iVar15 = local_1f8;
  if (local_1f4 == 0) {
    iVar15 = (int)local_220;
    uVar12 = local_220 & 0xffffffff;
    iVar6 = (int)local_220 + 1;
    local_220 = CONCAT44(local_220._4_4_,iVar6);
    if (local_220._4_4_ < iVar6) {
      FUN_140821520(&local_228,uVar12);
    }
    iVar6 = FUN_1407e3ed0(local_218,1);
    uVar13 = iVar6 >> 0x1f & 0x1f;
    iVar6 = iVar6 + uVar13;
    puVar18 = local_218;
    if (local_208 != (uint *)0x0) {
      puVar18 = local_208;
    }
    puVar18[iVar6 >> 5] = puVar18[iVar6 >> 5] & ~(1 << (((byte)iVar6 & 0x1f) - (char)uVar13 & 0x1f))
    ;
  }
  else {
    local_1f4 = local_1f4 + -1;
    local_1f8 = *(int *)(local_228 + 4 + (longlong)local_1f8 * 0x28);
    if (local_1f4 != 0) {
      *(undefined4 *)(local_228 + (longlong)local_1f8 * 0x28) = 0xffffffff;
    }
  }
  puVar18 = local_218;
  if (local_208 != (uint *)0x0) {
    puVar18 = local_208;
  }
  puVar18[(int)(iVar15 + (iVar15 >> 0x1f & 0x1fU)) >> 5] =
       puVar18[(int)(iVar15 + (iVar15 >> 0x1f & 0x1fU)) >> 5] | 1 << ((byte)iVar15 & 0x1f);
  plVar10 = (longlong *)(local_228 + (longlong)iVar15 * 0x28);
  if (plVar10 == (longlong *)0x0) {
    plVar10 = (longlong *)0x0;
  }
  else {
    *plVar10 = (longlong)puVar11;
    *(int *)(plVar10 + 1) = iVar7;
    *(int *)((longlong)plVar10 + 0xc) = iVar4;
    puVar11 = (undefined2 *)0x0;
    FUN_1407e2ac0(plVar10 + 2,param_2);
    *(undefined4 *)(plVar10 + 4) = 0xffffffff;
  }
  iVar7 = 0;
  if ((int)plVar10[1] == 0) {
    puVar16 = &DAT_1440413c0;
  }
  else {
    puVar16 = (undefined2 *)*plVar10;
    iVar7 = (int)plVar10[1] + -1;
  }
  uVar5 = FUN_1407e2500(iVar7,puVar16);
  local_2f0 = 0;
  local_2f8 = iVar15;
  FUN_1408ddfc0(&local_228,&local_2d8,uVar5,plVar10);
  if (puVar11 != (undefined2 *)0x0) {
    FUN_141962110(puVar11);
  }
  local_2e8 = (undefined2 *)0x0;
  local_2e0 = 0;
  FUN_1407f1030(&local_2e8,0xb);
  local_2e0._0_4_ = (int)local_2e0 + 0xb;
  if (local_2e0._4_4_ < (int)local_2e0) {
    FUN_1407f0b50(&local_2e8);
  }
  iVar4 = local_2e0._4_4_;
  iVar7 = (int)local_2e0;
  puVar11 = local_2e8;
  local_2f8 = CONCAT22(local_2f8._2_2_,0x3f);
  FUN_1408b7170(local_2e8,0xb,"FleetAlias");
  iVar15 = local_1f8;
  if (local_1f4 == 0) {
    iVar15 = (int)local_220;
    uVar12 = local_220 & 0xffffffff;
    iVar6 = (int)local_220 + 1;
    local_220 = CONCAT44(local_220._4_4_,iVar6);
    if (local_220._4_4_ < iVar6) {
      FUN_140821520(&local_228,uVar12);
    }
    iVar6 = FUN_1407e3ed0(local_218,1);
    uVar13 = iVar6 >> 0x1f & 0x1f;
    iVar6 = iVar6 + uVar13;
    puVar18 = local_218;
    if (local_208 != (uint *)0x0) {
      puVar18 = local_208;
    }
    puVar18[iVar6 >> 5] = puVar18[iVar6 >> 5] & ~(1 << (((byte)iVar6 & 0x1f) - (char)uVar13 & 0x1f))
    ;
  }
  else {
    local_1f4 = local_1f4 + -1;
    local_1f8 = *(int *)(local_228 + 4 + (longlong)local_1f8 * 0x28);
    if (local_1f4 != 0) {
      *(undefined4 *)(local_228 + (longlong)local_1f8 * 0x28) = 0xffffffff;
    }
  }
  puVar18 = local_218;
  if (local_208 != (uint *)0x0) {
    puVar18 = local_208;
  }
  puVar18[(int)(iVar15 + (iVar15 >> 0x1f & 0x1fU)) >> 5] =
       puVar18[(int)(iVar15 + (iVar15 >> 0x1f & 0x1fU)) >> 5] | 1 << ((byte)iVar15 & 0x1f);
  plVar10 = (longlong *)(local_228 + (longlong)iVar15 * 0x28);
  if (plVar10 == (longlong *)0x0) {
    plVar10 = (longlong *)0x0;
  }
  else {
    *plVar10 = (longlong)puVar11;
    *(int *)(plVar10 + 1) = iVar7;
    *(int *)((longlong)plVar10 + 0xc) = iVar4;
    puVar11 = (undefined2 *)0x0;
    FUN_1407e2ac0(plVar10 + 2,param_3);
    *(undefined4 *)(plVar10 + 4) = 0xffffffff;
  }
  iVar7 = (int)plVar10[1];
  if (iVar7 == 0) {
    puVar16 = &DAT_1440413c0;
  }
  else {
    puVar16 = (undefined2 *)*plVar10;
  }
  puVar9 = (undefined2 *)(ulonglong)(iVar7 - 1);
  if (iVar7 == 0) {
    puVar9 = (undefined2 *)0x0;
  }
  uVar5 = FUN_1407e2500(puVar9,puVar16);
  local_2f0 = 0;
  local_2f8 = iVar15;
  FUN_1408ddfc0(&local_228,&local_2d8,uVar5,plVar10);
  if (puVar11 != (undefined2 *)0x0) {
    FUN_141962110(puVar11);
  }
  local_2e8 = (undefined2 *)0x0;
  local_2e0 = 0;
  FUN_1407f1030(&local_2e8,0x14);
  local_2e0._0_4_ = (int)local_2e0 + 0x14;
  if (local_2e0._4_4_ < (int)local_2e0) {
    FUN_1407f0b50(&local_2e8);
  }
  iVar15 = local_2e0._4_4_;
  iVar4 = (int)local_2e0;
  puVar11 = local_2e8;
  local_2f8 = CONCAT22(local_2f8._2_2_,0x3f);
  FUN_1408b7170(local_2e8,0x14,"+properties.region:");
  iVar7 = (int)param_2[1];
  if (iVar4 < 2) {
    _Src = (void *)*param_2;
    local_2e8 = (undefined2 *)0x0;
    local_2b8 = (undefined2 *)0x0;
    puStack_2b0 = (uint *)CONCAT44(puStack_2b0._4_4_,iVar7);
    if (iVar7 == 0) {
      puVar16 = (undefined2 *)0x0;
      iVar7 = 0;
    }
    else {
      FUN_1407f0780(&local_2b8,iVar7,0);
      puVar16 = local_2b8;
      local_2e8 = local_2b8;
      memcpy(local_2b8,_Src,(longlong)iVar7 * 2);
      iVar7 = (int)puStack_2b0;
    }
  }
  else {
    iVar6 = iVar7 + -1;
    if (iVar7 == 0) {
      iVar6 = 0;
    }
    if ((iVar4 != 0) || (iVar7 = 1, iVar6 == 0)) {
      iVar7 = 0;
    }
    local_2d8 = puVar11;
    puVar11 = (undefined2 *)0x0;
    local_2d0 = iVar4;
    local_2cc = iVar15;
    if (iVar15 < iVar6 + iVar4 + iVar7) {
      FUN_1407f1030(&local_2d8);
    }
    FUN_141915370(&local_2d8,*param_2,iVar6);
    local_2e8 = local_2d8;
    puVar16 = local_2d8;
    iVar7 = local_2d0;
  }
  if (puVar11 != (undefined2 *)0x0) {
    FUN_141962110(puVar11);
  }
  puVar11 = (undefined2 *)0x0;
  local_108 = (undefined2 *)0x0;
  if (iVar7 == 0) {
    puVar16 = &DAT_1440413c0;
  }
  else if (puVar16 == (undefined2 *)0x0) {
    local_f8 = 0;
    local_100 = (undefined2 *)0x0;
    goto LAB_14093ab0d;
  }
  uVar12 = 0xffffffffffffffff;
  do {
    uVar14 = uVar12;
    uVar12 = uVar14 + 1;
  } while (puVar16[uVar12] != 0);
  local_2d8 = (undefined2 *)((ulonglong)local_2d8 & 0xffffffff00000000);
  FUN_1408b7a60(&local_2d8,(int)uVar12 * 4,puVar16,uVar12 & 0xffffffff);
  local_f8 = (int)local_2d8;
  uVar13 = (int)local_2d8 + 1;
  puVar9 = puVar11;
  if ((0x80 < uVar13) && (uVar13 != 0)) {
    puVar9 = (undefined2 *)FUN_14196fb10(0,(longlong)(int)uVar13,0);
    local_108 = puVar9;
  }
  local_2d8 = local_188;
  if (puVar9 != (undefined2 *)0x0) {
    local_2d8 = puVar9;
  }
  local_100 = local_2d8;
  FUN_1408b7300(&local_2d8,uVar13,puVar16,(int)uVar14 + 2);
LAB_14093ab0d:
  local_1b0 = 0;
  uStack_1a8 = 0;
  lVar8 = -1;
  local_1a0 = 0;
  uStack_198 = 0;
  do {
    lVar8 = lVar8 + 1;
  } while (*(char *)((longlong)local_100 + lVar8) != '\0');
  FUN_1408bcd20(&local_1b0);
  if (local_108 != (undefined2 *)0x0) {
    FUN_141962110();
  }
  local_2c0 = 0;
  local_2c8 = FUN_140db38c0(0x60);
  iVar7 = local_200;
  local_2b8._0_4_ = 0;
  local_2b8._4_4_ = 1;
  *(longlong *)local_2c8 = local_2c8;
  *(longlong *)(local_2c8 + 8) = local_2c8;
  *(longlong *)(local_2c8 + 0x10) = local_2c8;
  *(undefined2 *)(local_2c8 + 0x18) = 0x101;
  iStack_2a4 = 0;
  uStack_2a0 = 0;
  if (local_200 != 0) {
    puVar18 = local_218;
    if (local_208 != (uint *)0x0) {
      puVar18 = local_208;
    }
    uVar13 = *puVar18;
    puVar16 = puVar11;
    while (uVar13 == 0) {
      local_2b8._0_4_ = (int)puVar11 + 1;
      puVar11 = (undefined2 *)(ulonglong)(uint)local_2b8;
      uStack_2a0 = (int)puVar16 + 0x20;
      puVar16 = (undefined2 *)(ulonglong)uStack_2a0;
      if ((int)((local_200 + -1 >> 0x1f & 0x1fU) + local_200 + -1) >> 5 < (int)(uint)local_2b8) {
        iStack_2a4 = local_200;
        goto LAB_14093ac1d;
      }
      uVar13 = puVar18[(int)(uint)local_2b8];
    }
    local_2b8._4_4_ = -uVar13 & uVar13;
    uVar12 = (ulonglong)local_2b8._4_4_ * 2 | 1;
    lVar8 = 0x3f;
    if (uVar12 != 0) {
      for (; uVar12 >> lVar8 == 0; lVar8 = lVar8 + -1) {
      }
    }
    iStack_2a4 = (uStack_2a0 - 1) + (int)lVar8;
    if (local_200 < iStack_2a4) {
      iStack_2a4 = local_200;
    }
  }
LAB_14093ac1d:
  local_2a8 = 0xffffffff;
  local_1d8 = &local_228;
  uStack_250 = 0xffffffff;
  iStack_24c = iStack_2a4;
  local_248 = CONCAT44(uStack_29c,uStack_2a0);
  uStack_1d0._0_4_ = (uint)local_2b8;
  uStack_1d0._4_4_ = local_2b8._4_4_;
  local_1c8 = CONCAT44(local_200,-1 << ((byte)local_200 & 0x1f));
  uStack_260 = (uint)local_2b8;
  uStack_25c = local_2b8._4_4_;
  puStack_2b0 = local_218;
  local_258 = local_218;
  uStack_1b8 = local_248;
  local_268 = local_1d8;
  uStack_1c0._0_4_ = uStack_250;
  uStack_1c0._4_4_ = iStack_24c;
  do {
    puVar11 = (undefined2 *)0x0;
    if (((iStack_24c == iVar7) && (local_258 == local_218)) && (local_268 == &local_228)) {
      cVar2 = *(char *)((longlong)*(longlong **)(local_2c8 + 8) + 0x19);
      plVar10 = *(longlong **)(local_2c8 + 8);
      while (cVar2 == '\0') {
        thunk_FUN_146bca140(&local_2c8,&local_2c8,plVar10[2]);
        plVar3 = (longlong *)*plVar10;
        FUN_14090d7f0(plVar10 + 4);
        thunk_FUN_141962110(plVar10,0x60);
        plVar10 = plVar3;
        cVar2 = *(char *)((longlong)plVar3 + 0x19);
      }
      thunk_FUN_141962110(local_2c8,0x60);
      if (0xf < uStack_198) {
        uVar12 = uStack_198 + 1;
        lVar8 = local_1b0;
        if (0xfff < uVar12) {
          lVar8 = *(longlong *)(local_1b0 + -8);
          uVar12 = uStack_198 + 0x28;
          if (0x1f < (local_1b0 - lVar8) - 8U) {
                    /* WARNING: Subroutine does not return */
            _invalid_parameter_noinfo_noreturn();
          }
        }
        thunk_FUN_141962110(lVar8,uVar12);
      }
      if (local_2e8 != (undefined2 *)0x0) {
        FUN_141962110(local_2e8);
      }
      local_1e0 = 0;
      if (local_1e8 != 0) {
        FUN_141962110();
      }
      FUN_1408de910(&local_228,0);
      if (local_208 != (uint *)0x0) {
        FUN_141962110();
      }
      if (local_228 != 0) {
        FUN_141962110();
      }
      if (*local_278 != 0) {
        FUN_141962110();
      }
      if (*local_270 != 0) {
        FUN_141962110();
      }
      return;
    }
    local_68 = (undefined2 *)0x0;
    puVar1 = (undefined8 *)(*local_268 + (longlong)iStack_24c * 0x28);
    if (*(int *)(*local_268 + 8 + (longlong)iStack_24c * 0x28) == 0) {
      puVar16 = &DAT_1440413c0;
LAB_14093acd8:
      uVar12 = 0xffffffffffffffff;
      do {
        uVar14 = uVar12;
        uVar12 = uVar14 + 1;
      } while (puVar16[uVar12] != 0);
      local_2d8 = (undefined2 *)((ulonglong)local_2d8 & 0xffffffff00000000);
      FUN_1408b7a60(&local_2d8,(int)uVar12 * 4,puVar16,uVar12 & 0xffffffff);
      local_58 = (int)local_2d8;
      uVar13 = (int)local_2d8 + 1;
      if ((0x80 < uVar13) && (uVar13 != 0)) {
        puVar11 = (undefined2 *)FUN_14196fb10(0,(longlong)(int)uVar13,0);
        local_68 = puVar11;
      }
      local_2d8 = local_e8;
      if (puVar11 != (undefined2 *)0x0) {
        local_2d8 = puVar11;
      }
      local_60 = local_2d8;
      FUN_1408b7300(&local_2d8,uVar13,puVar16,(int)uVar14 + 2);
    }
    else {
      puVar16 = (undefined2 *)*puVar1;
      if (puVar16 != (undefined2 *)0x0) goto LAB_14093acd8;
      local_58 = 0;
      local_60 = (undefined2 *)0x0;
    }
    puVar11 = (undefined2 *)0x0;
    local_1c8 = 0;
    local_1d8 = (longlong *)0x0;
    uStack_1d0._0_4_ = 0;
    uStack_1d0._4_4_ = 0;
    uStack_1c0 = 0;
    lVar8 = -1;
    do {
      lVar8 = lVar8 + 1;
    } while (*(char *)((longlong)local_60 + lVar8) != '\0');
    FUN_1408bcd20(&local_1d8);
    plVar10 = (longlong *)FUN_1409081b0(&local_2c8,&local_2b8,&local_1d8);
    lVar8 = *plVar10;
    local_108 = (undefined2 *)0x0;
    if (*(int *)(puVar1 + 3) == 0) {
      puVar16 = &DAT_1440413c0;
LAB_14093adf0:
      uVar12 = 0xffffffffffffffff;
      do {
        uVar14 = uVar12;
        uVar12 = uVar14 + 1;
      } while (puVar16[uVar12] != 0);
      local_2d8 = (undefined2 *)((ulonglong)local_2d8 & 0xffffffff00000000);
      FUN_1408b7a60(&local_2d8,(int)uVar12 * 4,puVar16,uVar12 & 0xffffffff);
      local_f8 = (int)local_2d8;
      uVar13 = (int)local_2d8 + 1;
      if ((0x80 < uVar13) && (uVar13 != 0)) {
        puVar11 = (undefined2 *)FUN_14196fb10(0,(longlong)(int)uVar13,0);
        local_108 = puVar11;
      }
      local_2d8 = local_188;
      if (puVar11 != (undefined2 *)0x0) {
        local_2d8 = puVar11;
      }
      local_100 = local_2d8;
      FUN_1408b7300(&local_2d8,uVar13,puVar16,(int)uVar14 + 2);
    }
    else {
      puVar16 = (undefined2 *)puVar1[2];
      if (puVar16 != (undefined2 *)0x0) goto LAB_14093adf0;
      local_f8 = 0;
      local_100 = (undefined2 *)0x0;
    }
    lVar17 = -1;
    do {
      lVar17 = lVar17 + 1;
    } while (*(char *)((longlong)local_100 + lVar17) != '\0');
    FUN_1409735e0(lVar8 + 0x40);
    if (local_108 != (undefined2 *)0x0) {
      FUN_141962110();
    }
    if (0xf < uStack_1c0) {
      uVar12 = uStack_1c0 + 1;
      plVar10 = local_1d8;
      if (0xfff < uVar12) {
        plVar10 = (longlong *)local_1d8[-1];
        uVar12 = uStack_1c0 + 0x28;
        if (0x1f < (ulonglong)((longlong)local_1d8 + (-8 - (longlong)plVar10))) {
                    /* WARNING: Subroutine does not return */
          _invalid_parameter_noinfo_noreturn();
        }
      }
      thunk_FUN_141962110(plVar10,uVar12);
    }
    local_1c8 = 0;
    uStack_1c0._0_4_ = 0xf;
    uStack_1c0._4_4_ = 0;
    local_1d8 = (longlong *)((ulonglong)local_1d8 & 0xffffffffffffff00);
    if (local_68 != (undefined2 *)0x0) {
      FUN_141962110();
    }
    uStack_250 = uStack_250 & ~uStack_25c;
    FUN_1407e79b0(&uStack_260);
  } while( true );
}


