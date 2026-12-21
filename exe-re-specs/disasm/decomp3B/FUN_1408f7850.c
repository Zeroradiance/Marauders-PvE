
void FUN_1408f7850(longlong param_1,char param_2,longlong *param_3,char param_4)

{
  longlong *plVar1;
  int *piVar2;
  undefined8 uVar3;
  void *pvVar4;
  char cVar5;
  longlong lVar6;
  longlong *plVar7;
  longlong *plVar8;
  undefined8 *puVar9;
  wchar_t *pwVar10;
  longlong *plVar11;
  ulonglong uVar12;
  int iVar13;
  uint uVar14;
  longlong *plVar15;
  longlong lVar16;
  longlong *plVar17;
  undefined4 local_res20;
  longlong local_108;
  undefined8 local_100;
  uint local_f8;
  ulonglong local_f0;
  longlong *local_e8;
  undefined8 local_e0;
  void *local_d8;
  ulonglong local_d0;
  undefined4 local_c8;
  longlong *local_c0;
  undefined8 local_b8;
  int local_b0;
  longlong local_a8;
  undefined8 local_a0;
  longlong local_98;
  undefined8 local_90;
  longlong local_88;
  undefined8 local_80;
  longlong *local_78;
  longlong *plStack_70;
  int local_68;
  wchar_t *local_60;
  int local_58;
  undefined4 uStack_54;
  wchar_t *local_50;
  longlong *plStack_48;
  
  if (param_4 == '\0') {
    plVar11 = (longlong *)0x0;
    local_c0 = (longlong *)0x0;
    local_b8 = 0;
    plVar15 = plVar11;
    if (param_2 == '\0') {
      local_f8 = 0;
      plVar17 = plVar11;
      if ((int)param_3[1] != 0) {
        do {
          lVar16 = *param_3;
          local_50 = (wchar_t *)0x0;
          plStack_48 = (longlong *)0x0;
          lVar6 = FUN_140db38c0(0x88);
          plVar7 = plVar11;
          if (lVar6 != 0) {
            plVar7 = (longlong *)FUN_1408bfc40(lVar6,(longlong)(int)(uint)plVar17 * 0x10 + lVar16);
          }
          plVar8 = (longlong *)FUN_140db38c0(0x18);
          plStack_70 = plVar11;
          if (plVar8 != (longlong *)0x0) {
            *(undefined4 *)(plVar8 + 1) = 1;
            *(undefined4 *)((longlong)plVar8 + 0xc) = 1;
            *plVar8 = (longlong)&PTR_FUN_144043c08;
            plVar8[2] = (longlong)plVar7;
            plStack_70 = plVar8;
          }
          local_78 = plVar7;
          FUN_1407e6c40(&local_78,plVar7,plVar7);
          plVar8 = plStack_70;
          plVar7 = local_78;
          if ((plStack_70 != (longlong *)0x0) &&
             (*(int *)(plStack_70 + 1) = (int)plStack_70[1] + 1, plStack_70 != (longlong *)0x0)) {
            plVar1 = plStack_70 + 1;
            *(int *)plVar1 = (int)*plVar1 + -1;
            if ((int)*plVar1 == 0) {
              (**(code **)*plStack_70)(plStack_70);
              piVar2 = (int *)((longlong)plVar8 + 0xc);
              *piVar2 = *piVar2 + -1;
              if (*piVar2 == 0) {
                (**(code **)(*plVar8 + 8))(plVar8,1);
              }
            }
          }
          cVar5 = FUN_1408b9560(plVar7,&local_50,0);
          uVar14 = (uint)plVar17;
          if (cVar5 != '\0') {
            local_a8 = 0;
            local_a0 = 0;
            FUN_1407f1030(&local_a8,0xb);
            iVar13 = (int)local_a0 + 0xb;
            local_a0 = CONCAT44(local_a0._4_4_,iVar13);
            if (local_a0._4_4_ < iVar13) {
              FUN_1407f0b50(&local_a8);
            }
            FUN_1408b7170(local_a8,0xb,"playername",0xb,0x3f);
            pwVar10 = local_50;
            puVar9 = (undefined8 *)FUN_141a72d90(local_50,&local_a8);
            plVar17 = (longlong *)puVar9[1];
            uVar3 = *puVar9;
            if (plVar17 != (longlong *)0x0) {
              *(int *)(plVar17 + 1) = (int)plVar17[1] + 1;
            }
            if (local_a8 != 0) {
              FUN_141962110();
            }
            local_98 = 0;
            local_90 = 0;
            FUN_1407f1030(&local_98,2);
            iVar13 = (int)local_90 + 2;
            local_90 = CONCAT44(local_90._4_4_,iVar13);
            if (local_90._4_4_ < iVar13) {
              FUN_1407f0b50(&local_98);
            }
            FUN_1408b7170(local_98,2,&DAT_14408ee10,2,0x3f);
            FUN_141a72ee0(uVar3,&local_f0,&local_98);
            if (local_98 != 0) {
              FUN_141962110();
            }
            local_88 = 0;
            local_80 = 0;
            FUN_1407f1030(&local_88,6);
            iVar13 = (int)local_80 + 6;
            local_80 = CONCAT44(local_80._4_4_,iVar13);
            if (local_80._4_4_ < iVar13) {
              FUN_1407f0b50(&local_88);
            }
            FUN_1408b7170(local_88,6,"score",6,0x3f);
            puVar9 = (undefined8 *)FUN_141a72d90(pwVar10,&local_88);
            plVar7 = (longlong *)puVar9[1];
            uVar3 = *puVar9;
            if (plVar7 != (longlong *)0x0) {
              *(int *)(plVar7 + 1) = (int)plVar7[1] + 1;
            }
            if (local_88 != 0) {
              FUN_141962110();
            }
            local_108 = 0;
            local_100 = 0;
            FUN_1407f1030(&local_108,2);
            iVar13 = (int)local_100 + 2;
            local_100 = CONCAT44(local_100._4_4_,iVar13);
            if (local_100._4_4_ < iVar13) {
              FUN_1407f0b50(&local_108);
            }
            FUN_1408b7170(local_108,2,&DAT_14408ee64,2,0x3f);
            FUN_141a72ee0(uVar3,&local_60,&local_108);
            if (local_108 != 0) {
              FUN_141962110();
            }
            local_d8 = (void *)0x0;
            local_d0 = 0;
            FUN_1407e2080(&local_d8,&local_f0);
            pwVar10 = L"";
            if (local_58 != 0) {
              pwVar10 = local_60;
            }
            local_68 = _wtoi(pwVar10);
            local_res20 = (int)plVar15 + 1;
            local_b8 = CONCAT44(local_b8._4_4_,local_res20);
            if (local_b8._4_4_ < (int)local_res20) {
              FUN_1407f0900(&local_c0,plVar15);
              local_res20 = (uint)local_b8;
            }
            pvVar4 = local_d8;
            lVar16 = (longlong)(int)local_d0;
            plVar15 = local_c0 + (longlong)(int)plVar15 * 3;
            *plVar15 = 0;
            *(int *)(plVar15 + 1) = (int)local_d0;
            if ((int)local_d0 == 0) {
              *(undefined4 *)((longlong)plVar15 + 0xc) = 0;
            }
            else {
              FUN_1407f0780(plVar15,local_d0 & 0xffffffff,0);
              memcpy((void *)*plVar15,pvVar4,lVar16 * 2);
            }
            *(int *)(plVar15 + 2) = local_68;
            if (pvVar4 != (void *)0x0) {
              FUN_141962110(pvVar4);
            }
            if (local_60 != (wchar_t *)0x0) {
              FUN_141962110();
            }
            if (plVar7 != (longlong *)0x0) {
              plVar15 = plVar7 + 1;
              *(int *)plVar15 = (int)*plVar15 + -1;
              if ((int)*plVar15 == 0) {
                (**(code **)*plVar7)(plVar7);
                piVar2 = (int *)((longlong)plVar7 + 0xc);
                *piVar2 = *piVar2 + -1;
                if (*piVar2 == 0) {
                  (**(code **)(*plVar7 + 8))(plVar7,1);
                }
              }
            }
            if (local_f0 != 0) {
              FUN_141962110();
            }
            if (plVar17 != (longlong *)0x0) {
              plVar15 = plVar17 + 1;
              *(int *)plVar15 = (int)*plVar15 + -1;
              if ((int)*plVar15 == 0) {
                (**(code **)*plVar17)(plVar17);
                piVar2 = (int *)((longlong)plVar17 + 0xc);
                *piVar2 = *piVar2 + -1;
                if (*piVar2 == 0) {
                  (**(code **)(*plVar17 + 8))(plVar17,1);
                }
              }
            }
            plVar15 = (longlong *)(ulonglong)local_res20;
            uVar14 = local_f8;
          }
          if (plVar8 != (longlong *)0x0) {
            plVar17 = plVar8 + 1;
            *(int *)plVar17 = (int)*plVar17 + -1;
            if ((int)*plVar17 == 0) {
              (**(code **)*plVar8)(plVar8);
              piVar2 = (int *)((longlong)plVar8 + 0xc);
              *piVar2 = *piVar2 + -1;
              if (*piVar2 == 0) {
                (**(code **)(*plVar8 + 8))(plVar8,1);
              }
            }
          }
          plVar17 = plStack_48;
          if (plStack_48 != (longlong *)0x0) {
            plVar7 = plStack_48 + 1;
            *(int *)plVar7 = (int)*plVar7 + -1;
            if ((int)*plVar7 == 0) {
              (**(code **)*plStack_48)(plStack_48);
              piVar2 = (int *)((longlong)plVar17 + 0xc);
              *piVar2 = *piVar2 + -1;
              if (*piVar2 == 0) {
                (**(code **)(*plVar17 + 8))(plVar17,1);
              }
            }
          }
          local_f8 = uVar14 + 1;
          plVar17 = (longlong *)(ulonglong)local_f8;
        } while (local_f8 != *(uint *)(param_3 + 1));
      }
      plVar11 = local_c0;
      FUN_1408d21e0(param_1 + 0x2098,1,&local_c0);
    }
    else {
      local_e8 = (longlong *)0x0;
      local_f0 = local_f0 & 0xffffffffffffff00;
      local_e0 = 0;
      FUN_1407f4080(param_1 + 0x2098,&local_f0);
      plVar17 = local_e8;
      for (iVar13 = (int)local_e0; iVar13 != 0; iVar13 = iVar13 + -1) {
        if (*plVar17 != 0) {
          FUN_141962110();
        }
        plVar17 = plVar17 + 3;
      }
      if (local_e8 != (longlong *)0x0) {
        FUN_141962110(local_e8);
        plVar11 = (longlong *)0x0;
        plVar15 = (longlong *)0x0;
      }
    }
    uVar14 = (uint)plVar15;
    plVar17 = plVar11;
    while (uVar14 != 0) {
      if (*plVar17 != 0) {
        FUN_141962110();
      }
      plVar17 = plVar17 + 3;
      uVar14 = (int)plVar15 - 1;
      plVar15 = (longlong *)(ulonglong)uVar14;
    }
    if (plVar11 != (longlong *)0x0) {
      FUN_141962110(plVar11);
    }
    goto LAB_1408f7db8;
  }
  if (param_4 == '\x01') {
    param_1 = param_1 + 0x20a8;
    if (param_2 == '\0') {
      local_res20 = (uint)CONCAT21(local_res20._2_2_,0 < (int)param_3[1]) << 8;
LAB_1408f7daf:
      local_res20 = CONCAT31(local_res20._1_3_,1);
    }
    else {
      local_res20 = (uint)local_res20._2_2_ << 0x10;
    }
  }
  else {
    if (param_4 == '\x03') {
      uVar12 = 0;
      local_f0 = 0;
      local_e8 = (longlong *)0x0;
      if (param_2 == '\0') {
        if ((int)param_3[1] != 0) {
          do {
            local_78 = (longlong *)0x0;
            plStack_70 = (longlong *)0x0;
            FUN_1408d5930(&local_60,(longlong)(int)uVar12 * 0x10 + *param_3);
            cVar5 = FUN_1408b9560(local_60,&local_78,0);
            if (cVar5 != '\0') {
              local_108 = 0;
              local_100 = 0;
              FUN_1407f1030(&local_108,0xb);
              iVar13 = (int)local_100 + 0xb;
              local_100 = CONCAT44(local_100._4_4_,iVar13);
              if (local_100._4_4_ < iVar13) {
                FUN_1407f0b50(&local_108);
              }
              FUN_1408b7170(local_108,0xb,"playername",0xb,0x3f);
              plVar11 = local_78;
              puVar9 = (undefined8 *)FUN_141a72d90(local_78,&local_108);
              plVar15 = (longlong *)puVar9[1];
              uVar3 = *puVar9;
              if (plVar15 != (longlong *)0x0) {
                *(int *)(plVar15 + 1) = (int)plVar15[1] + 1;
              }
              if (local_108 != 0) {
                FUN_141962110();
              }
              local_108 = 0;
              local_100 = 0;
              FUN_1407f1030(&local_108,2);
              iVar13 = (int)local_100 + 2;
              local_100 = CONCAT44(local_100._4_4_,iVar13);
              if (local_100._4_4_ < iVar13) {
                FUN_1407f0b50(&local_108);
              }
              FUN_1408b7170(local_108,2,&DAT_14408ee10,2,0x3f);
              FUN_141a72ee0(uVar3,&local_f0,&local_108);
              if (local_108 != 0) {
                FUN_141962110();
              }
              local_108 = 0;
              local_100 = 0;
              FUN_1407f1030(&local_108,6);
              iVar13 = (int)local_100 + 6;
              local_100 = CONCAT44(local_100._4_4_,iVar13);
              if (local_100._4_4_ < iVar13) {
                FUN_1407f0b50(&local_108);
              }
              FUN_1408b7170(local_108,6,"score",6,0x3f);
              puVar9 = (undefined8 *)FUN_141a72d90(plVar11,&local_108);
              plVar11 = (longlong *)puVar9[1];
              uVar3 = *puVar9;
              if (plVar11 != (longlong *)0x0) {
                *(int *)(plVar11 + 1) = (int)plVar11[1] + 1;
              }
              if (local_108 != 0) {
                FUN_141962110();
              }
              local_108 = 0;
              local_100 = 0;
              FUN_1407f1030(&local_108,2);
              iVar13 = (int)local_100 + 2;
              local_100 = CONCAT44(local_100._4_4_,iVar13);
              if (local_100._4_4_ < iVar13) {
                FUN_1407f0b50(&local_108);
              }
              FUN_1408b7170(local_108,2,&DAT_14408ee64,2,0x3f);
              FUN_141a72ee0(uVar3,&local_50,&local_108);
              if (local_108 != 0) {
                FUN_141962110();
              }
              local_d8 = (void *)0x0;
              local_d0 = 0;
              FUN_1407e2080(&local_d8,&local_f0);
              pwVar10 = L"";
              if ((int)plStack_48 != 0) {
                pwVar10 = local_50;
              }
              local_b0 = _wtoi(pwVar10);
              pvVar4 = local_d8;
              lVar16 = (longlong)(int)local_d0;
              local_c0 = (longlong *)0x0;
              local_b8 = CONCAT44(local_b8._4_4_,(int)local_d0);
              if ((int)local_d0 == 0) {
                local_b8 = local_d0 & 0xffffffff;
              }
              else {
                FUN_1407f0780(&local_c0,local_d0 & 0xffffffff,0);
                memcpy(local_c0,pvVar4,lVar16 * 2);
              }
              FUN_1408d2310(param_1 + 0x20c8,1,&local_c0);
              if (pvVar4 != (void *)0x0) {
                FUN_141962110(pvVar4);
              }
              if (local_50 != (wchar_t *)0x0) {
                FUN_141962110();
              }
              if (plVar11 != (longlong *)0x0) {
                plVar17 = plVar11 + 1;
                *(int *)plVar17 = (int)*plVar17 + -1;
                if ((int)*plVar17 == 0) {
                  (**(code **)*plVar11)(plVar11);
                  piVar2 = (int *)((longlong)plVar11 + 0xc);
                  *piVar2 = *piVar2 + -1;
                  if (*piVar2 == 0) {
                    (**(code **)(*plVar11 + 8))(plVar11,1);
                  }
                }
              }
              if (local_f0 != 0) {
                FUN_141962110();
              }
              if (plVar15 != (longlong *)0x0) {
                plVar11 = plVar15 + 1;
                *(int *)plVar11 = (int)*plVar11 + -1;
                if ((int)*plVar11 == 0) {
                  (**(code **)*plVar15)(plVar15);
                  piVar2 = (int *)((longlong)plVar15 + 0xc);
                  *piVar2 = *piVar2 + -1;
                  if (*piVar2 == 0) {
                    (**(code **)(*plVar15 + 8))(plVar15,1);
                  }
                }
              }
              plVar15 = (longlong *)CONCAT44(uStack_54,local_58);
              if (plVar15 != (longlong *)0x0) {
                plVar11 = plVar15 + 1;
                *(int *)plVar11 = (int)*plVar11 + -1;
                if ((int)*plVar11 == 0) {
                  (**(code **)*plVar15)(plVar15);
                  piVar2 = (int *)((longlong)plVar15 + 0xc);
                  *piVar2 = *piVar2 + -1;
                  if (*piVar2 == 0) {
                    (**(code **)(*plVar15 + 8))(plVar15,1);
                  }
                }
              }
              plVar15 = plStack_70;
              if (plStack_70 != (longlong *)0x0) {
                plVar11 = plStack_70 + 1;
                *(int *)plVar11 = (int)*plVar11 + -1;
                if ((int)*plVar11 == 0) {
                  (**(code **)*plStack_70)(plStack_70);
                  piVar2 = (int *)((longlong)plVar15 + 0xc);
                  *piVar2 = *piVar2 + -1;
                  if (*piVar2 == 0) {
                    (**(code **)(*plVar15 + 8))(plVar15,1);
                  }
                }
              }
              FUN_1408c2e50(param_3);
              return;
            }
            plVar15 = (longlong *)CONCAT44(uStack_54,local_58);
            if (plVar15 != (longlong *)0x0) {
              plVar11 = plVar15 + 1;
              *(int *)plVar11 = (int)*plVar11 + -1;
              if ((int)*plVar11 == 0) {
                (**(code **)*plVar15)(plVar15);
                piVar2 = (int *)((longlong)plVar15 + 0xc);
                *piVar2 = *piVar2 + -1;
                if (*piVar2 == 0) {
                  (**(code **)(*plVar15 + 8))(plVar15,1);
                }
              }
            }
            plVar15 = plStack_70;
            if (plStack_70 != (longlong *)0x0) {
              plVar11 = plStack_70 + 1;
              *(int *)plVar11 = (int)*plVar11 + -1;
              if ((int)*plVar11 == 0) {
                (**(code **)*plStack_70)(plStack_70);
                piVar2 = (int *)((longlong)plVar15 + 0xc);
                *piVar2 = *piVar2 + -1;
                if (*piVar2 == 0) {
                  (**(code **)(*plVar15 + 8))(plVar15,1);
                }
              }
            }
            uVar14 = (int)uVar12 + 1;
            uVar12 = (ulonglong)uVar14;
          } while (uVar14 != *(uint *)(param_3 + 1));
        }
        FUN_1407e2ac0(&local_d8,&local_f0);
        local_c8 = (int)local_e0;
        FUN_1408d2310(param_1 + 0x20c8,0,&local_d8);
        uVar12 = local_f0;
      }
      else {
        local_c8 = (int)local_e0;
        local_d8 = (void *)0x0;
        local_d0 = 0;
        FUN_1408d2310(param_1 + 0x20c8,0,&local_d8);
      }
      if (uVar12 != 0) {
        FUN_141962110(uVar12);
      }
      goto LAB_1408f7db8;
    }
    if (param_4 == '\x02') {
      param_1 = param_1 + 0x20b8;
    }
    else {
      if (param_4 != '\x04') goto LAB_1408f7db8;
      param_1 = param_1 + 0x20d8;
    }
    if (param_2 == '\0') goto LAB_1408f7daf;
    local_res20 = local_res20 & 0xffffff00;
  }
  FUN_1407f4080(param_1,&local_res20);
LAB_1408f7db8:
  plVar15 = (longlong *)*param_3;
  for (iVar13 = (int)param_3[1]; iVar13 != 0; iVar13 = iVar13 + -1) {
    if (*plVar15 != 0) {
      FUN_141962110();
    }
    plVar15 = plVar15 + 2;
  }
  if (*param_3 != 0) {
    FUN_141962110();
  }
  return;
}


