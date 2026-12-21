
/* WARNING: Globals starting with '_' overlap smaller symbols at the same address */

undefined8 * FUN_1408c08e0(undefined8 *param_1)

{
  undefined8 **ppuVar1;
  longlong *plVar2;
  longlong *plVar3;
  int iVar4;
  int iVar5;
  undefined8 *puVar6;
  longlong *plVar7;
  longlong lVar8;
  undefined8 uVar9;
  undefined8 *puVar10;
  uint uVar11;
  uint uVar12;
  uint uVar13;
  undefined1 local_res8 [8];
  undefined8 *local_98;
  undefined8 local_90;
  longlong local_88;
  undefined8 local_80;
  undefined8 local_78;
  undefined4 uStack_70;
  undefined4 uStack_6c;
  undefined8 local_68 [2];
  longlong local_58 [2];
  longlong local_48 [2];
  undefined1 local_38 [16];
  
  FUN_1408c12d0();
  *param_1 = &PTR_FUN_14408afa8;
  param_1[5] = &PTR_LAB_14408b450;
  FUN_143446c00(param_1 + 0x42b);
  ppuVar1 = (undefined8 **)(param_1 + 0x466);
  param_1[0x44a] = 0;
  plVar2 = param_1 + 0x468;
  param_1[1099] = 0;
  param_1[0x44c] = 0;
  param_1[0x44d] = 0;
  param_1[0x44e] = 0;
  param_1[0x44f] = 0;
  param_1[0x450] = 0;
  param_1[0x453] = 0;
  param_1[0x454] = 0;
  param_1[0x455] = 0;
  uVar11 = uRam00000001457f22cc;
  param_1[0x458] = 0;
  param_1[0x459] = 0;
  *(undefined4 *)(param_1 + 0x456) = 0;
  *(undefined4 *)((longlong)param_1 + 0x22b4) = 0;
  *(undefined4 *)(param_1 + 0x457) = 0;
  *(uint *)((longlong)param_1 + 0x22bc) = uVar11;
  uVar11 = uRam00000001457f22c4 & uRam00000001457f22d4;
  uVar12 = uRam00000001457f22c8 & uRam00000001457f22d8;
  uVar13 = uRam00000001457f22cc & uRam00000001457f22dc;
  *(uint *)(param_1 + 0x45a) = _DAT_1457f22c0 & _DAT_1457f22d0;
  *(uint *)((longlong)param_1 + 0x22d4) = uVar11;
  *(uint *)(param_1 + 0x45b) = uVar12;
  *(uint *)((longlong)param_1 + 0x22dc) = uVar13;
  param_1[0x45c] = 0;
  param_1[0x45d] = 0;
  param_1[0x45e] = 0;
  uVar11 = uRam00000001457f22cc;
  param_1[0x462] = 0;
  param_1[0x463] = 0;
  *(undefined4 *)(param_1 + 0x460) = 0;
  *(undefined4 *)((longlong)param_1 + 0x2304) = 0;
  *(undefined4 *)(param_1 + 0x461) = 0;
  *(uint *)((longlong)param_1 + 0x230c) = uVar11;
  uVar11 = uRam00000001457f22c4 & uRam00000001457f22d4;
  uVar12 = uRam00000001457f22c8 & uRam00000001457f22d8;
  uVar13 = uRam00000001457f22cc & uRam00000001457f22dc;
  *(uint *)(param_1 + 0x464) = _DAT_1457f22c0 & _DAT_1457f22d0;
  *(uint *)((longlong)param_1 + 0x2324) = uVar11;
  *(uint *)(param_1 + 0x465) = uVar12;
  *(uint *)((longlong)param_1 + 0x232c) = uVar13;
  *ppuVar1 = (undefined8 *)0x0;
  param_1[0x467] = 0;
  *plVar2 = 0;
  *(undefined4 *)(param_1 + 0x469) = 0;
  param_1[0x46a] = 0;
  param_1[0x46b] = 0;
  param_1[0x46c] = 0;
  param_1[0x46e] = 0;
  param_1[0x46f] = 0;
  param_1[0x472] = 0;
  param_1[0x473] = 0;
  param_1[0x474] = 0;
  param_1[0x475] = 0;
  param_1[0x481] = 0;
  param_1[0x482] = 0;
  param_1[0x484] = 0;
  param_1[0x485] = 0;
  param_1[0x489] = 0;
  param_1[0x48a] = 0;
  param_1[0x48d] = 0;
  param_1[0x48f] = 0;
  param_1[0x490] = 0;
  param_1[0x491] = 0;
  param_1[0x492] = 0;
  param_1[0x493] = 0;
  param_1[0x494] = 0;
  param_1[0x495] = 0;
  param_1[0x496] = 0;
  param_1[0x497] = 0;
  param_1[0x498] = 0;
  param_1[0x499] = 0;
  param_1[0x49b] = 0;
  param_1[0x49c] = 0;
  param_1[0x49d] = 0;
  param_1[0x49e] = 0;
  param_1[0x49f] = 0;
  param_1[0x4a0] = 0;
  param_1[0x4a1] = 0;
  puVar10 = param_1 + 0x4b2;
  param_1[0x4a2] = 0;
  param_1[0x4a3] = 0;
  param_1[0x4a4] = 0;
  *(undefined4 *)(param_1 + 0x4a5) = 0;
  param_1[0x4a6] = 0;
  param_1[0x4a7] = 0;
  param_1[0x4a8] = 0;
  param_1[0x4a9] = 0;
  param_1[0x4aa] = 0;
  param_1[0x4ab] = 0;
  param_1[0x4ad] = 0;
  param_1[0x4af] = 0;
  param_1[0x4b0] = 0;
  *(undefined1 *)(param_1 + 0x4b1) = 0;
  *puVar10 = 0;
  param_1[0x4b3] = 0;
  FUN_1407f1030(puVar10,5);
  iVar4 = *(int *)(param_1 + 0x4b3);
  *(int *)(param_1 + 0x4b3) = iVar4 + 5;
  if (*(int *)((longlong)param_1 + 0x259c) < iVar4 + 5) {
    FUN_1407f0b50(puVar10);
  }
  FUN_1408b7170(*puVar10,5,&DAT_14408e138,5,0x3f);
  param_1[0x4b4] = 0;
  param_1[0x4b5] = 0;
  *(undefined4 *)(param_1 + 0x4b6) = 0x40400000;
  param_1[0x4b7] = 0;
  param_1[0x4b8] = 0;
  param_1[0x4b9] = 0;
  param_1[0x4ba] = 0;
  param_1[0x4bb] = 0;
  param_1[0x4bc] = 0;
  param_1[0x4bd] = 0;
  param_1[0x4bf] = 0;
  param_1[0x4c0] = 0;
  param_1[0x4c2] = 0;
  FUN_1408bd6c0(param_1 + 0x4c4);
  param_1[0x4c6] = 0;
  param_1[0x4c7] = 0;
  param_1[0x4c8] = 0;
  param_1[0x4c9] = 0;
  param_1[0x4ca] = 0;
  param_1[0x4cb] = 0;
  param_1[0x4cc] = 0;
  param_1[0x4cd] = 0;
  param_1[0x4ce] = 0;
  param_1[0x4cf] = 0;
  param_1[0x4d0] = 0;
  param_1[0x4d1] = 0;
  param_1[0x4d2] = 0;
  param_1[0x4d3] = 0;
  param_1[0x4d4] = 0;
  param_1[0x4d6] = 0;
  param_1[0x4d7] = 0;
  param_1[0x4d8] = 0;
  param_1[0x4d9] = 0;
  param_1[0x4da] = 0;
  param_1[0x4db] = 0;
  param_1[0x4dc] = 0;
  param_1[0x4dd] = 0;
  param_1[0x4de] = 0;
  param_1[0x4df] = 0;
  param_1[0x4e0] = 0;
  param_1[0x4e1] = 0;
  param_1[0x4e3] = 0;
  param_1[0x4e4] = 0;
  param_1[0x4e6] = 0;
  param_1[0x4e7] = 0;
  param_1[0x4e8] = 0;
  param_1[0x4e9] = 0;
  FUN_1408bd6c0(param_1 + 0x4ec);
  param_1[0x4ee] = 0;
  param_1[0x4ef] = 0;
  param_1[0x4f2] = 0;
  *(undefined4 *)(param_1 + 0x4f3) = 0;
  *(undefined4 *)((longlong)param_1 + 0x279c) = 0x80;
  *(undefined4 *)(param_1 + 0x4f4) = 0xffffffff;
  *(undefined4 *)((longlong)param_1 + 0x27a4) = 0;
  param_1[0x4f6] = 0;
  *(undefined4 *)(param_1 + 0x4f7) = 0;
  param_1[0x4f9] = 0;
  param_1[0x4fa] = 0;
  param_1[0x4fb] = 0;
  param_1[0x4fc] = 0;
  param_1[0x4fd] = 0;
  param_1[0x4fe] = 0;
  param_1[0x4ff] = 0;
  param_1[0x500] = 0;
  *(undefined4 *)(param_1 + 0x501) = 0;
  FUN_141a553b0((longlong)param_1 + 0x280c,&DAT_144087e45,1);
  puVar10 = param_1 + 0x506;
  *puVar10 = 0;
  plVar3 = param_1 + 0x508;
  param_1[0x507] = 0;
  *plVar3 = 0;
  param_1[0x509] = 0;
  param_1[0x503] = 0;
  param_1[0x504] = 0;
  *(undefined4 *)(param_1 + 0x505) = 0;
  if (puVar10 != local_68) {
    *puVar10 = 0;
    param_1[0x507] = 0;
  }
  if (plVar3 != local_58) {
    if (*plVar3 != 0) {
      FUN_141962110();
    }
    *plVar3 = 0;
    param_1[0x509] = 0;
  }
  param_1[0x50a] = 0;
  param_1[0x50b] = 0;
  param_1[0x50c] = 0;
  param_1[0x50d] = 0;
  param_1[0x50e] = 0;
  param_1[0x50f] = 0;
  param_1[0x510] = 0;
  param_1[0x511] = 0;
  param_1[0x512] = 0;
  param_1[0x514] = 0;
  param_1[0x515] = 0;
  param_1[0x516] = 0;
  param_1[0x517] = 0;
  param_1[0x519] = 0;
  param_1[0x51a] = 0;
  *(undefined2 *)((longlong)param_1 + 0x28d9) = 0;
  param_1[0x51c] = 0;
  param_1[0x51d] = 0;
  param_1[0x51e] = 0;
  param_1[0x51f] = 0;
  puVar6 = (undefined8 *)FUN_140db38c0(0x18);
  puVar10 = (undefined8 *)0x0;
  if (puVar6 != (undefined8 *)0x0) {
    *puVar6 = 0;
    puVar6[1] = 0;
    puVar6[2] = 0;
    puVar10 = puVar6;
  }
  param_1[0x523] = puVar10;
  puVar6 = param_1 + 0x536;
  param_1[0x522] = puVar10;
  param_1[0x524] = 0;
  param_1[0x525] = 0;
  param_1[0x526] = 0;
  param_1[0x527] = 0;
  param_1[0x528] = 0;
  param_1[0x529] = 0;
  param_1[0x52a] = 0;
  param_1[0x52b] = 0;
  param_1[0x52c] = 0;
  param_1[0x52d] = 0;
  param_1[0x52e] = 0;
  param_1[0x52f] = 0;
  param_1[0x531] = 0;
  param_1[0x532] = 0;
  param_1[0x533] = 0;
  param_1[0x534] = 0;
  *(undefined4 *)(param_1 + 0x535) = 8;
  *puVar6 = 0;
  param_1[0x537] = 0;
  FUN_1407f1030(puVar6,6);
  iVar4 = *(int *)(param_1 + 0x537);
  *(int *)(param_1 + 0x537) = iVar4 + 6;
  if (*(int *)((longlong)param_1 + 0x29bc) < iVar4 + 6) {
    FUN_1407f0b50(puVar6);
  }
  FUN_1408b7170(*puVar6,6,"2.0.0",6,0x3f);
  puVar10 = param_1 + 0x538;
  *puVar10 = 0;
  param_1[0x539] = 0;
  FUN_1407f1030(puVar10,6);
  iVar4 = *(int *)(param_1 + 0x539);
  *(int *)(param_1 + 0x539) = iVar4 + 6;
  if (*(int *)((longlong)param_1 + 0x29cc) < iVar4 + 6) {
    FUN_1407f0b50(puVar10);
  }
  FUN_1408b7170(*puVar10,6,"3.0.0",6,0x3f);
  puVar10 = param_1 + 0x53a;
  *puVar10 = 0;
  param_1[0x53b] = 0;
  FUN_1407f1030(puVar10,6);
  iVar4 = *(int *)(param_1 + 0x53b);
  *(int *)(param_1 + 0x53b) = iVar4 + 6;
  if (*(int *)((longlong)param_1 + 0x29dc) < iVar4 + 6) {
    FUN_1407f0b50(puVar10);
  }
  FUN_1408b7170(*puVar10,6,"1.0.0",6,0x3f);
  param_1[0x53c] = 0;
  param_1[0x53d] = 0;
  plVar3 = param_1 + 0x53e;
  *plVar3 = 0;
  param_1[0x53f] = 0;
  local_78 = FUN_140901960;
  param_1[0x541] = 0;
  param_1[0x542] = 0;
  param_1[0x543] = 0;
  param_1[0x544] = 0;
  *(undefined4 *)(param_1 + 0x448) = 0x42700000;
  *(undefined4 *)((longlong)param_1 + 0x2244) = 0x42700000;
  *(undefined4 *)(param_1 + 0x449) = 0x42700000;
  *(undefined4 *)((longlong)param_1 + 0x228c) = 0x3e4ccccd;
  *(undefined4 *)(param_1 + 0x452) = 0x3ea8f5c3;
  *(undefined1 *)((longlong)param_1 + 0x241a) = 2;
  *(undefined1 *)(param_1 + 0x30c) = 0;
  uStack_70 = 0;
  plVar7 = (longlong *)FUN_14196fb10(0,0x30);
  if (plVar7 != (longlong *)0x0) {
    *plVar7 = (longlong)&PTR_FUN_144040de0;
    lVar8 = FUN_141929500();
    plVar7[2] = lVar8;
    *plVar7 = (longlong)&PTR_FUN_14408c938;
    FUN_141c43970(plVar7 + 3,param_1);
    *(undefined4 *)(plVar7 + 4) = (undefined4)local_78;
    *(undefined4 *)((longlong)plVar7 + 0x24) = local_78._4_4_;
    *(undefined4 *)(plVar7 + 5) = uStack_70;
    *(undefined4 *)((longlong)plVar7 + 0x2c) = uStack_6c;
  }
  if (local_48 != plVar2) {
    if (plVar7 == (longlong *)0x0) {
      if ((*(int *)(param_1 + 0x469) != 0) &&
         (puVar10 = (undefined8 *)*plVar2, puVar10 != (undefined8 *)0x0)) {
        (**(code **)*puVar10)(puVar10,0);
        if (*plVar2 != 0) {
          lVar8 = FUN_14196fb10(*plVar2,0,0);
          *plVar2 = lVar8;
        }
        *(undefined4 *)(param_1 + 0x469) = 0;
      }
    }
    else {
      (**(code **)(*plVar7 + 0x40))(plVar7,plVar2);
    }
  }
  if (plVar7 != (longlong *)0x0) {
    (**(code **)*plVar7)(plVar7,0);
    lVar8 = FUN_14196fb10(plVar7,0,0);
    if (lVar8 != 0) {
      FUN_141962110(lVar8);
    }
  }
  uVar9 = FUN_141a0b4b0();
  puVar10 = (undefined8 *)FUN_141915060(uVar9,local_res8,plVar2,0);
  param_1[0x46a] = *puVar10;
  *(undefined1 *)(param_1 + 0x451) = 0;
  *(undefined4 *)(param_1 + 0x4ae) = 1;
  *(undefined4 *)(param_1 + 0x4be) = 0x43700000;
  uVar9 = FUN_1427d8240();
  param_1[0x4c1] = uVar9;
  *(undefined1 *)(param_1 + 0x488) = 0;
  local_98 = (undefined8 *)0x0;
  local_90 = 0;
  FUN_1407f1030(&local_98,0x40);
  local_90._0_4_ = (int)local_90 + 0x40;
  if (local_90._4_4_ < (int)local_90) {
    FUN_1407f0b50(&local_98);
  }
  iVar5 = local_90._4_4_;
  iVar4 = (int)local_90;
  puVar10 = local_98;
  FUN_1408b7170(local_98,0x40,"https://1lv5atybp2.execute-api.eu-central-1.amazonaws.com/prod/",0x40
                ,0x3f);
  if (ppuVar1 != &local_98) {
    if (*ppuVar1 != (undefined8 *)0x0) {
      FUN_141962110();
    }
    *ppuVar1 = puVar10;
    *(int *)(param_1 + 0x467) = iVar4;
    *(int *)((longlong)param_1 + 0x233c) = iVar5;
    puVar10 = (undefined8 *)0x0;
  }
  if (puVar10 != (undefined8 *)0x0) {
    FUN_141962110(puVar10);
  }
  uVar9 = FUN_141a11d90(local_38);
  FUN_141a18060(uVar9,&local_88,0);
  if (plVar3 != &local_88) {
    if (*plVar3 != 0) {
      FUN_141962110();
    }
    *plVar3 = local_88;
    *(undefined4 *)(param_1 + 0x53f) = (undefined4)local_80;
    *(undefined4 *)((longlong)param_1 + 0x29fc) = local_80._4_4_;
    local_80 = 0;
    local_88 = 0;
  }
  if (local_88 != 0) {
    FUN_141962110(local_88);
  }
  return param_1;
}


