/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.stmt;

import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstBool;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNull;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstStr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.ast.miscs.Swc4jAstSwitchCase;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.stmt.Swc4jAstSwitchStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstUsingDecl;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConstantUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.PatternExtractionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.VariableUtils;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.LoopLabelInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.math.BigDecimal;
import java.util.*;

/**
 * Generator for switch statements.
 * <p>
 * Handles both tableswitch (dense cases) and lookupswitch (sparse cases).
 */
public final class SwitchStatementProcessor extends BaseAstProcessor<Swc4jAstSwitchStmt> {
    private static final double DENSITY_THRESHOLD = 0.5;
    private static final int MAX_TABLE_SWITCH_RANGE = 10000;
    /**
     * The label of case null.
     */
    private static final Object NULL_LABEL = new Object();

    /**
     * Instantiates a new Switch statement processor.
     *
     * @param compiler the compiler
     */
    public SwitchStatementProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    /**
     * Collect the labels of the cases.
     *
     * @return the indices of the cases by their labels. A label that no value of the type equals is missing.
     */
    private Map<Object, Integer> analyzeLabels(Swc4jAstSwitchStmt switchStmt, String type)
            throws Swc4jByteCodeCompilerException {
        Map<Object, Integer> labels = new LinkedHashMap<>();
        for (int i = 0; i < switchStmt.getCases().size(); i++) {
            Swc4jAstSwitchCase switchCase = switchStmt.getCases().get(i);
            if (switchCase.getTest().isEmpty()) {
                continue;
            }
            Object label = getLabel(switchCase.getTest().get(), type);
            if (label != null && labels.putIfAbsent(label, i) != null) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), switchCase,
                        "Duplicate case value: " + (label == NULL_LABEL ? "null" : label));
            }
        }
        return labels;
    }

    /**
     * Declare the variables of all clauses, which form one block. A function can share a variable that another clause
     * declares, so the holders are created before the dispatch.
     */
    private void declareVariables(CodeBuilder code, ClassWriter classWriter, List<Swc4jAstSwitchCase> cases)
            throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        LocalVariableTable localVariableTable = context.getLocalVariableTable();
        for (Swc4jAstSwitchCase switchCase : cases) {
            for (ISwc4jAstStmt stmt : switchCase.getCons()) {
                if (stmt instanceof Swc4jAstUsingDecl) {
                    throw new Swc4jByteCodeCompilerException(getSourceCode(), stmt,
                            "A using declaration is not supported directly in a case clause, because its scope is "
                                    + "unclear. Put the statements of the clause in a block");
                }
                for (Swc4jAstBindingIdent bindingIdent : PatternExtractionUtils.getDeclaredNames(stmt)) {
                    LocalVariable localVariable = localVariableTable.enterDeclaration(bindingIdent);
                    if (localVariable != null && localVariable.needsHolder()
                            && !localVariableTable.isHoisted(localVariable)) {
                        VariableUtils.storeDefaultValue(code, classWriter, localVariable);
                        context.addEarlyDeclaration(bindingIdent);
                    }
                }
            }
        }
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstSwitchStmt switchStmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        LocalVariableTable localVariableTable = context.getLocalVariableTable();
        List<String> labelNames = context.popPendingLabelNames();
        String discriminantType =
                compiler.getExpressionProcessor().generateValue(code, classWriter, switchStmt.getDiscriminant(), null);
        String type = TypeConversionUtils.getPrimitiveType(discriminantType);
        List<Swc4jAstSwitchCase> cases = switchStmt.getCases();
        Map<Object, Integer> labels = analyzeLabels(switchStmt, type);
        int defaultIndex = -1;
        for (int i = 0; i < cases.size(); i++) {
            if (cases.get(i).getTest().isEmpty()) {
                if (defaultIndex >= 0) {
                    throw new Swc4jByteCodeCompilerException(getSourceCode(), cases.get(i),
                            "Duplicate default case in switch statement");
                }
                defaultIndex = i;
            }
        }
        // The jumps to each case. The last list has the jumps that match no case.
        List<List<Jump>> jumps = new ArrayList<>();
        for (int i = 0; i <= cases.size(); i++) {
            jumps.add(new ArrayList<>());
        }
        List<Jump> defaultJumps = jumps.get(defaultIndex < 0 ? cases.size() : defaultIndex);
        if (!TypeConversionUtils.isPrimitiveType(discriminantType)) {
            // Null matches no case but case null
            int slot = localVariableTable.allocateTemporary(discriminantType);
            code.astore(slot);
            code.aload(slot);
            Integer nullIndex = labels.remove(NULL_LABEL);
            jumps.get(nullIndex != null ? nullIndex : defaultIndex < 0 ? cases.size() : defaultIndex)
                    .add(new Jump(code.getCurrentOffset(), Jump.BRANCH));
            code.ifnull(0);
            code.aload(slot);
            TypeConversionUtils.unboxWrapperType(code, classWriter, discriminantType);
        } else {
            labels.remove(NULL_LABEL);
        }
        localVariableTable.enterScope();
        declareVariables(code, classWriter, cases);
        generateDispatch(code, classWriter, type, labels, jumps, defaultJumps);
        LoopLabelInfo breakLabel = new LoopLabelInfo(labelNames);
        context.pushBreakLabel(breakLabel);
        for (int i = 0; i < cases.size(); i++) {
            patch(code, jumps.get(i));
            for (ISwc4jAstStmt stmt : cases.get(i).getCons()) {
                if (code.isReachable()) {
                    compiler.getStatementProcessor().generate(code, classWriter, stmt, returnTypeInfo);
                }
            }
        }
        localVariableTable.exitScope();
        context.popBreakLabel();
        patch(code, jumps.get(cases.size()));
        CodeGeneratorUtils.patchLabelPositions(code, breakLabel, code.getCurrentOffset());
    }

    /**
     * Compare the value on the stack with each label.
     */
    private void generateComparisons(
            CodeBuilder code,
            ClassWriter classWriter,
            String type,
            Map<Object, Integer> labels,
            List<List<Jump>> jumps,
            List<Jump> defaultJumps) {
        var cp = classWriter.getConstantPool();
        int slot = compiler.getMemory().getCompilationContext().getLocalVariableTable().allocateTemporary(type);
        CodeGeneratorUtils.storeVariable(code, slot, type);
        for (Map.Entry<Object, Integer> entry : labels.entrySet()) {
            CodeGeneratorUtils.loadParameter(code, slot, type);
            switch (type) {
                case ConstantJavaType.ABBR_LONG -> {
                    code.ldc2_w(cp.addLong((Long) entry.getKey()));
                    code.lcmp();
                }
                case ConstantJavaType.ABBR_FLOAT -> {
                    code.ldc(cp.addFloat((Float) entry.getKey()));
                    code.fcmpl();
                }
                default -> {
                    code.ldc2_w(cp.addDouble((Double) entry.getKey()));
                    code.dcmpl();
                }
            }
            jumps.get(entry.getValue()).add(new Jump(code.getCurrentOffset(), Jump.BRANCH));
            code.ifeq(0);
        }
        defaultJumps.add(new Jump(code.getCurrentOffset(), Jump.BRANCH));
        code.gotoLabel(0);
    }

    private void generateDispatch(
            CodeBuilder code,
            ClassWriter classWriter,
            String type,
            Map<Object, Integer> labels,
            List<List<Jump>> jumps,
            List<Jump> defaultJumps) {
        var cp = classWriter.getConstantPool();
        if (labels.isEmpty()) {
            TypeConversionUtils.popByType(code, type);
            defaultJumps.add(new Jump(code.getCurrentOffset(), Jump.BRANCH));
            code.gotoLabel(0);
            return;
        }
        switch (type) {
            case ConstantJavaType.ABBR_INTEGER, ConstantJavaType.ABBR_BOOLEAN, ConstantJavaType.ABBR_BYTE,
                 ConstantJavaType.ABBR_CHARACTER, ConstantJavaType.ABBR_SHORT ->
                    generateIntSwitch(code, labels, jumps, defaultJumps);
            case ConstantJavaType.ABBR_LONG, ConstantJavaType.ABBR_FLOAT, ConstantJavaType.ABBR_DOUBLE ->
                    generateComparisons(code, classWriter, type, labels, jumps, defaultJumps);
            case ConstantJavaType.LJAVA_LANG_STRING ->
                    generateStringSwitch(code, classWriter, labels, jumps, defaultJumps);
            default -> {
                // The other types with labels are enums
                code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_LANG_ENUM, "ordinal", ConstantJavaDescriptor.__I));
                generateIntSwitch(code, labels, jumps, defaultJumps);
            }
        }
    }

    private void generateIntSwitch(
            CodeBuilder code, Map<Object, Integer> labels, List<List<Jump>> jumps, List<Jump> defaultJumps) {
        Map<Integer, List<Jump>> targets = new TreeMap<>();
        labels.forEach((label, index) -> targets.put((Integer) label, jumps.get(index)));
        generateSwitchInstruction(code, targets, defaultJumps);
    }

    /**
     * Switch on the hash code of the string first, then compare it with the labels that have the hash code.
     */
    private void generateStringSwitch(
            CodeBuilder code,
            ClassWriter classWriter,
            Map<Object, Integer> labels,
            List<List<Jump>> jumps,
            List<Jump> defaultJumps) {
        var cp = classWriter.getConstantPool();
        int slot = compiler.getMemory().getCompilationContext().getLocalVariableTable()
                .allocateTemporary(ConstantJavaType.LJAVA_LANG_STRING);
        code.astore(slot);
        Map<Integer, List<String>> labelsByHashCode = new TreeMap<>();
        for (Object label : labels.keySet()) {
            labelsByHashCode.computeIfAbsent(label.hashCode(), key -> new ArrayList<>()).add((String) label);
        }
        Map<Integer, List<Jump>> hashCodeJumps = new TreeMap<>();
        labelsByHashCode.keySet().forEach(hashCode -> hashCodeJumps.put(hashCode, new ArrayList<>()));
        code.aload(slot);
        code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRING, "hashCode", ConstantJavaDescriptor.__I));
        generateSwitchInstruction(code, hashCodeJumps, defaultJumps);
        for (Map.Entry<Integer, List<String>> entry : labelsByHashCode.entrySet()) {
            patch(code, hashCodeJumps.get(entry.getKey()));
            for (String label : entry.getValue()) {
                code.aload(slot);
                code.ldc(cp.addString(label));
                code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRING,
                        ConstantJavaMethod.METHOD_EQUALS, ConstantJavaDescriptor.LJAVA_LANG_OBJECT__Z));
                jumps.get(labels.get(label)).add(new Jump(code.getCurrentOffset(), Jump.BRANCH));
                code.ifne(0);
            }
            defaultJumps.add(new Jump(code.getCurrentOffset(), Jump.BRANCH));
            code.gotoLabel(0);
        }
    }

    private void generateSwitchInstruction(
            CodeBuilder code, Map<Integer, List<Jump>> targets, List<Jump> defaultJumps) {
        int[] keys = targets.keySet().stream().mapToInt(Integer::intValue).toArray();
        int switchPc;
        if (shouldUseTableSwitch(keys)) {
            int low = keys[0];
            int high = keys[keys.length - 1];
            switchPc = code.tableswitch(low, high);
            for (int value = low; value <= high; value++) {
                targets.getOrDefault(value, defaultJumps).add(new Jump(switchPc, value - low));
            }
        } else {
            switchPc = code.lookupswitch(keys);
            for (int i = 0; i < keys.length; i++) {
                targets.get(keys[i]).add(new Jump(switchPc, i));
            }
        }
        defaultJumps.add(new Jump(switchPc, Jump.SWITCH_DEFAULT));
    }

    /**
     * Get the enum member that a label refers to.
     *
     * @return the member, or null if the label is something else
     */
    private EnumMember getEnumMember(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        String name = expr instanceof Swc4jAstMemberExpr memberExpr
                ? compiler.getTypeResolver().extractMemberExprPropName(memberExpr) : null;
        String owner = name == null
                ? null : ValueLocation.getClassReference(compiler, ((Swc4jAstMemberExpr) expr).getObj());
        JavaTypeInfo typeInfo = owner == null
                ? null : compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
        return typeInfo == null || !typeInfo.getEnumValues().containsKey(name) ? null : new EnumMember(
                "L" + owner + ";", typeInfo.getEnumMemberOrdinal(name), typeInfo.getEnumValues().get(name));
    }

    /**
     * Get the constant of a case clause in the type of the discriminant.
     *
     * @return the constant, {@link #NULL_LABEL} for null, or null if no value of the discriminant can match
     */
    private Object getLabel(ISwc4jAstExpr testExpr, String type) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr expr = AstUtils.stripParentheses(testExpr);
        if (expr instanceof Swc4jAstNull) {
            return NULL_LABEL;
        }
        EnumMember enumMember = getEnumMember(expr);
        if (ConstantJavaType.LJAVA_LANG_STRING.equals(type)) {
            if (expr instanceof Swc4jAstStr str) {
                return str.getValue();
            } else if (enumMember != null && enumMember.value instanceof String value) {
                return value;
            }
        } else if (ConstantJavaType.ABBR_BOOLEAN.equals(type)) {
            if (expr instanceof Swc4jAstBool bool) {
                return bool.isValue() ? 1 : 0;
            }
        } else if (TypeConversionUtils.isPrimitiveType(type)) {
            BigDecimal number = ConstantUtils.getNumber(expr);
            if (number == null && expr instanceof Swc4jAstStr str && str.getValue().length() == 1) {
                number = BigDecimal.valueOf(str.getValue().charAt(0));
            }
            if (number == null && enumMember != null && enumMember.value instanceof Integer value) {
                // A number is compared with the declared value and not with the position
                number = BigDecimal.valueOf(value);
            }
            if (number != null) {
                return switch (type) {
                    // 0 and -0 are the same label
                    case ConstantJavaType.ABBR_DOUBLE -> number.doubleValue() + 0.0;
                    case ConstantJavaType.ABBR_FLOAT -> number.floatValue() + 0.0f;
                    case ConstantJavaType.ABBR_LONG -> ConstantUtils.toLong(number);
                    default -> ConstantUtils.toInt(number);
                };
            }
        } else if (enumMember != null && enumMember.type.equals(type)) {
            return enumMember.ordinal;
        }
        throw new Swc4jByteCodeCompilerException(getSourceCode(), testExpr,
                "Switch case value must be a constant " + TypeConversionUtils.descriptorToTypeName(type) + ": "
                        + AstUtils.getSourceText(compiler, testExpr));
    }

    private void patch(CodeBuilder code, List<Jump> jumps) {
        int target = code.getCurrentOffset();
        for (Jump jump : jumps) {
            if (jump.entry == Jump.BRANCH) {
                code.patchShort(jump.pc + 1, target - jump.pc);
            } else {
                code.patchSwitch(jump.pc, jump.entry, target);
            }
        }
    }

    private boolean shouldUseTableSwitch(int[] keys) {
        if (keys.length == 0) {
            return false;
        }
        long range = (long) keys[keys.length - 1] - keys[0] + 1;
        return range <= MAX_TABLE_SWITCH_RANGE && (double) keys.length / range >= DENSITY_THRESHOLD;
    }

    /**
     * An enum member in a label.
     *
     * @param type    the type descriptor of the enum
     * @param ordinal the position of the member
     * @param value   the declared value
     */
    private record EnumMember(String type, int ordinal, Object value) {
    }

    /**
     * A jump to patch.
     *
     * @param pc    the offset of the branch or of the switch instruction
     * @param entry the entry of the switch instruction, {@link #SWITCH_DEFAULT} or {@link #BRANCH}
     */
    private record Jump(int pc, int entry) {
        private static final int BRANCH = -2;
        private static final int SWITCH_DEFAULT = -1;
    }
}
